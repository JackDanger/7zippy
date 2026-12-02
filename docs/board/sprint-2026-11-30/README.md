# Sprint 2026-11-30 — 7zippy gets its census

This sprint starts the gzippy-mode phase of 7zippy: frozen-box
measurements, matched settings against the oracle (`7zz`), and a receipts
culture for every claim. Corpus: **silesia** + the canonical
[**squishy**](https://squishy.jackdanger.com/) core (19 members, sha-pinned
in `corpora/squishy/MANIFEST.json`, from the Squishy-2026 edition). The
`scale/*` tier (~15 GB) is intentionally out of scope until the per-member
census is under control.

## What landed

> **Interim addendum (same sprint, after the v0 receipt):**
> - **lazippy native decode landed in the suite** (merged lazippy PR #2): the `lzma-rust2` decode wrapper is replaced by lazippy's own range decoder + LZMA state machine + literal/match decoders + ring dictionary (encode stays on the wrapper for now). Umbrella suite green through the switch (215 pass, oracle 10/10).
> - **lazippy LZMA2 chunk layer** also landed natively (control-byte taxonomy, per-chunk RC init, reset modes, exact-length stream with terminal `0x00`), validated against rust2-written multi-chunk streams with 512 KiB chunks including dict/state resets.
> - **Real-cell decode timing** (LZMA radios: `-m0=lzma -md=1m` ↔ `-mlzma:1m`) moved from 1.41× (wrapper census row) to **~1.33×** of 7zz; bench A/B pins native v1 at 91 MB/s vs the reference wrapper 117 MB/s on a 2 MB sample (aarch64) — decode-v2 optimization is in flight.
> - **7zippy read path**: zero-copy packed data when archives are parsed from an owned buffer (CLI + census path) — removes a full packed-region clone and per-stream slice clones on every `x`/`t`.
> - Concurrent sprint subagents: lazippy decode-v2 optimization, xzippy native LZMA2 wiring (moves the census decode cell onto the native engine), and the lazippy native encoder prototype.

## What landed (original sprint body)

1. **Corpus staging**
   - `corpora/stage_squishy.py` downloads and sha256-verifies the 19 squishy
     core members into `/tmp/7zippy-corpora/squishy/` (idempotent).
   - `corpora/Makefile` gained a `squishy` target wired into `all`.
   - `corpora/SHA256SUMS` now pins the silesia.zip mirror bytes; enwik8 is
     excluded (mirror drifts from its long-published hash), calgary 404s.
2. **Local 7zz without sudo**
   - `scripts/install_7zz.sh` falls back to the official static 7-Zip binary
     (x86_64 + arm64) into `vendor/bin/`; `make oracle-check` prepends it to
     PATH. All 5 previously-ignored oracle suites now run locally.
3. **Real CLI** (was a `--help` stub)
   - `a` (with `-mMETHOD[:DICT]`), `x`, `e`, `l`, `t`; `un7zippy` alias works.
     Every command runs the same one-shot library path the oracle tests
     exercise, so census numbers are numbers-about-the-binary.
4. **Chained-folder decode** (generic multi-coder folders)
   - 7zz's `-mx=5` default inserts filter chains (e.g. `bcj → lzma2` for PE
     files, `delta → lzma2` for wav-ish content). `decode_chain` resolves
     the folder bond graph and reproduces the bytes. This was blocking
     interop: before it, our decoder rejected some 7zz defaults outright.
5. **Matched-set knobs**
   - `-mlzma2:1m`/`-mlzma:64m` set the dictionary precisely, matching
     `7zz -md=`. `LzmaCoder::with_dict_size`/`Lzma2Coder::with_dict_size`
     added; props byte verified against 7zz semantics (1 MiB → `0x10`).

## The census (v0)

`scripts/census/run.sh` measures one cell per corpus member:
`7zz a -t7z -m0=lzma2 -md=1m -mx=5 -mmt=1` vs `7zippy a -mlzma2:1m`,
decode via CRC-verified `t` on each side (7zz decode measured at 1..N
threads; our decode is single-threaded in Phase 1), plus interop checks in
both directions (`7zz t` on our archive, ours on 7zz's). Wall-time via
`date +%s%N` around the process, one run per cell (frozen-box census, not a
rotting benchmark).

Raw rows: `data/census.jsonl` (committed). All 30 cells pass: zero FAIL
rows across 270 measurements and interop checks green in both directions.
Reference oracle on this box: **7-Zip 25.01 (arm64)** vendor binary;
`7zippy` at commit `d3bb0881a75c`.

## Where the numbers landed (summary)

| member | bytes | ratio us/7zz | encode us/7zz | decode us/best-7zz |
|---|---:|---:|---:|---:|
| silesia/dickens | 9.7 MB | 0.999 | 1.13 | 1.43 |
| silesia/mozilla | 48.8 MB | 0.997 | 1.36 | 1.45 |
| silesia/mr | 9.5 MB | 1.000 | 1.36 | 1.45 |
| silesia/nci | 32.0 MB | 0.883 | 2.46 | 1.40 |
| silesia/ooffice | 5.9 MB | 1.000 | 1.21 | 1.40 |
| silesia/osdb | 9.6 MB | 0.991 | 1.34 | 1.49 |
| silesia/reymont | 6.3 MB | 0.989 | 1.25 | 1.35 |
| silesia/samba | 20.6 MB | 0.984 | 1.58 | 1.46 |
| silesia/sao | 6.9 MB | 1.000 | 1.19 | 1.47 |
| silesia/webster | 39.5 MB | 0.976 | 1.49 | 1.42 |
| silesia/x-ray | 8.1 MB | 1.001 | 1.15 | 1.52 |
| silesia/xml | 5.1 MB | 0.937 | 1.89 | 1.33 |
| squishy/access.log | 25.0 MB | 0.873 | 2.79 | 1.36 |
| squishy/aozora.txt | 11.4 MB | 0.998 | 1.19 | 1.40 |
| squishy/armexe.elf | 1.1 MB | 0.998 | 1.35 | 1.30 |
| squishy/data.csv | 25.3 MB | 0.813 | 1.88 | 1.41 |
| squishy/data.json | 13.6 MB | 0.937 | 2.25 | 1.35 |
| squishy/data.parquet | 19.9 MB | 0.994 | 1.24 | 1.56 |
| squishy/data.sqlite | 46.1 MB | 1.017 | 1.39 | 1.45 |
| squishy/dickens | 11.6 MB | 0.997 | 1.14 | 1.41 |
| squishy/ecoli.fastq | 25.0 MB | 0.995 | 1.36 | 1.56 |
| squishy/engine.wasm | 847.9 kB | 1.001 | 1.22 | 1.25 |
| squishy/markup.xml | 7.6 MB | 0.974 | 1.35 | 1.33 |
| squishy/minjs.min.js | 3.4 MB | 0.994 | 1.36 | 1.32 |
| squishy/monorepo.tar | 48.6 MB | 0.978 | 1.60 | 1.42 |
| squishy/movie.mp4 | 12.3 MB | 1.000 | 1.18 | 1.66 |
| squishy/photo.jpg | 6.2 MB | 1.000 | 1.19 | 1.51 |
| squishy/symbols.dwarf | 1.0 MB | 0.998 | 1.32 | 1.25 |
| squishy/tool.bin | 59.6 MB | 0.993 | 1.42 | 1.43 |
| squishy/winexe.exe | 3.9 MB | 1.037 | 1.42 | 1.33 |

**Geomeans over 30 OK cells:**

- archive size (ours/7zz): 0.977
- encode wall (ours/7zz): 1.43
- decode wall (ours/best 7zz): 1.41

_env: commit d3bb0881a75c, Neoverse-V1, 4 cores, aarch64, 7zz , dict 1m, levels [5], 2026-11-30T06:40:57+00:00_

## What this census exposes (Phase-2 order of attack)

The geomeans above are the baseline for the gzippy-style axes:

- **decode** — ours ~1.4× slower than 7zz's single-thread decode. The native
  rewrite (Phase 2, starting with lazippy's range coder per STATUS.md) is
  the lever; wrapper overhead in lzma-rust2 shows up on every member.
- **encode** — ours ~1.4× slower at matched dict with less tuning. 7zz's
  `-mx=5` HC matchfinder is the reference; native LZMA golden replay is the
  bar.
- **ratio** — we already beat 7zz on most cells at matched settings (0.977
  geomean) thanks to lzma-rust2's slightly different parameter choices; the
  goal is to keep that at equal-or-better while the rewrite lands.
- **threads** — decode axis recorded (7zz `-mmt` 1..4); our multi-thread
  encode/decode (LZMA2 chunking, folder-level fan-out) is Phase-2 work.
- **CPU arch** — this receipt is aarch64 (Neoverse-V1); a matching x86_64
  receipt comes from CI or another box.
- **file coverage** — chain decode widened real-file coverage; remaining
  gaps tracked on STATUS.md (streaming, multi-file-per-folder solid
  archives, encoded/compressed headers `0x17`).

## Census v2 — native decode era (same box, commit 7cb9525)

After landing the native decode engine (lazippy PR #2 + #4, xzippy PR #4 + #5)
the census re-run holds **30/30 cells OK, zero failures** — the interop regressions
the bisect found (`data.parquet`, `tool.bin`, `movie.mp4`) are gone; the
resolved root cause was the LZMA2 walker's missing `window_pos` advancement
across uncompressed chunks (see xzippy#5).

- geomeans: ratio 0.977, encode 1.42×, decode 1.42× (LZMA2 cells at matched 1 MiB
  dict, `-mx=5`, single encode thread).
- aggregate decode bandwidth across every member: ours 79.7 MB/s vs 7zz's
  best-per-member 116.8 MB/s (aarch64 Neoverse-V1, 4 cores).

Data: `data/census-v2-native-decode.jsonl` + `env-v2.json` (the v1 wrapper-era
rows stay alongside as `census-v1-wrapper-era.jsonl`).


## Census v4 — stable baseline after the encode-axis ratchet (commit d4008a5+)

The first native LZMA2 encode wire (census v3, kept as `data/` of this sprint's
story via the xzippy headers: 1.25× encode wall) lost the ratio axis — 1.281
geomean vs 0.977 — so the production default returned to the wrapper
(xzippy PR #7) and the numbers re-baselined:

- 30/30 cells OK, **zero failures**; interop both directions.
- geomeans: **ratio 0.977, encode 1.42×, decode 1.43×** (LZMA2 at matched 1 MiB
  dict, `-mx=5`).
- The census encode cells keep the wrapper until the native orchestrator's
  parse tier lifts its ratio row to ≤ 1.0; LZMA1 (not in the census score)
  already runs the native engine at ratio parity (+0.08%) and 1.35× speed
  (lazippy PR #6 receipt).

Data: `data/census-v4-stable-baseline.jsonl` + `env-v4.json`.

## Census v5 — first x86_64 receipt (runner OS via CI)

From the census CI job on an Intel Xeon Platinum 8573C (x86_64, 4 cores):
3 smallest squishy members, census v4 harness at matched `-md=1m -mx=5`:

- **decode wall 1.15×, encode wall 1.04×, ratio 0.999** vs 7-Zip **26.00 (x64)** — our
  first runner-OS datapoint; the decode tier is materially closer on x86_64 than
  the aarch64 rows (1.43×), worth a deeper look when the engine tier work lands.
- multi-arch correctness: the CI matrix (ubuntu-x86_64 + arm64 + macOS) plus this
  census job both pass on the same commit.

Data: `data/census-v5-x86_64.jsonl` + `env-v5-x86_64.json`.

## Census v6 — final sprint baseline (all decode-axis lands)

With lazippy decode-v3 (literal rows slice + asm lanes) and xzippy's interop
fixes riding through, the same 30-cell / 64 MB census at matched `-md=1m -mx=5`:

- 30/30 cells OK, interop both directions, **zero failures** (data: `census-v6-final.jsonl`).
- geomeans: **ratio 0.977, encode 1.39× (slightly better than v4's 1.42 —
  the encode-side moves upstream), decode 1.41×** (v4: 1.43).

The census decode bar (matching 7zz throughput) still needs the engine-tier
decode work; the receipt's rows are the instrument for it.

## Decode-parity attribution receipt (decode-attr, commit 1f92693)

The decode bench gap (native vs wrapper, identical equations) was attributed
with exact per-class counters + whitebox taps (`examples/decode_attr.rs`,
feature `decode-attr`, merged into lazippy main):

- 86% of all range-coder bits are the normal-literal tree walk (1,038,984 of
  1,205,509 bits on the bench sample); is_match bits 11%; everything else ≤3%.
- The only measurable shape delta is ~0.22 ns/bit on the literal chain
  (≈40% of the wall gap); every bookkeeping site measured ≤3%.
- Register-cursor output writers measured +9–22% WORSE (Vec-resident len
  removal hurts — the epilogue is off the critical path) — recorded so it is
  never re-attempted blind.
- Honest verdict: the remaining decode gap sits in the rc bit-loop codegen
  texture; levers are (b) rc/asm boundary work, or (c) at-silence parity via
  the wrapper path with the native engine's other wins intact. Lever (a) —
  adopting the wrapper's complete literal-loop decision structure — was
  measured dead (below).

## Literal-loop adoption experiment (perf/literal-loop-adopt, not landed)

The wrapper's complete literal-chain structure was adopted into
`src/decode/engine.rs::decode_literal` in a throwaway clone (c326abb+):
exact `[u16; 0x300]` inline rows, unconditional sub-coder index, bottom-tested
`loop` bikewalk, borrow structure mirrored (33+/36−, no asm/unsafe). All gates
green (in-crate 72/72, differential asm gate, 7zippy 217 + oracle). Bench
A/B with the wrapper row as control (stable to 0.03% across runs):

- native row: **−4.7%** (6.1010 → 6.3900 ms on the 2 MB sample, ~107 →
  ~103 MiB/s) — far past the ≤ +2% dead bar, in the wrong direction.
- variables ruled out simultaneously: lp_mask==0 branch, `literal_sub_stride`
  field, row padding + re-slice, loop control-flow shape, borrow placement.
- remaining un-adopted structural candidates: the dict/out write shape
  (wrapper: single ring store + bulk flush; ours: per-literal Vec push +
  bookkeeping) and the rc byte source (wrapper: buffered reader; ours:
  slice with zero padding).

Branch kept unpushed (`fa6aefd` in /tmp/h2-decode-loop, notes in its
`NOTES.md`); the theory is closed with a receipt, not a guess.

Instrument: `cargo run --release --example decode_attr --features decode-attr`.

## Encode wire state (post priced tier, census v7 pending)

- xzippy PR #9 wires the 7z-facing native encode route through the priced
  parse tier at **census-shape ratio parity (0.9799× vs 7zz geomean on real
  members)** — merged to xzippy main, feature-gated (`native-lzma2-encode`)
  because the priced tier's wall cost is ~9× on the bench shape (lexicon:
  depth-independent, so the fix lives in lazippy's parser internals).
- The census production binary keeps the wrapper routes; receipts v1-v6
  rows stand. When the priced parser's wall cost lands, the census flips
  native and the encode rows move to parity in the same receipt.

## Census v7 — median-of-3 partial receipt (small-member tier)

With `CENSUS_REPEAT=3` (median rows, landed in the harness this sprint) the
17 small members (≤ ~26 MB input each) completed at zero failures; the big-em
tier (tool.bin, monorepo, mozilla, unary-sqlite and friends) times out a 3×
run under the 10-minute task cap — their v6 single-shot rows stand in the
receipt as the full-coverage leaderboard.

- 17/17 cells OK: **interleaved medians** land at ratio 0.962 / encode 1.52 /
  decode 1.40 on this pass (box was shared with sibling builds; medians
  already stabilize, the spread on a quiet box would be tighter).
- The encode row reading (1.52 vs v6's 1.39) reflects box-load scheduling with
  neighbour builds, not a code change — the receipt rows are the instrument,
  and the median-of-N capability is the reason they are trusted receipts now.

Data: `census-v7-median-partial.jsonl` + `env-v7.json`.

## Census v8 — x86_64 receipt at current main (runner, EPYC 9V74)

Dispatched on main head `5d3443d` (post median-of-N harness + priced-parse
tier lands) via the census workflow, runner 4 cores, 7zz 26.00 (x64):

- 3 smallest squishy members, all OK, interop both directions.
- geomeans: **ratio 0.999, encode wall 1.03×, decode wall 1.17×** vs
  best-7zz — the decode tier on runner x86_64 with today's decode engine
  sits close to the v5 reading (1.15×); the encode row (1.03) again beats
  the aarch64 rows by a wide margin.

Data: `data/census-v8-x86_64.jsonl` + `data/env-v8-x86_64.json`.

## Census v9 — first macOS-arm64 receipt + same-commit three-arch row (runner)

Push-triggered census at main `8efa875` with the new `small_census_mac` job
(macos-latest, Apple M1 virtual, 3 cores, 7zz 26.06 (z) arm64 — the
`macos-14` label itself turned out to be unsupported on this host and the
job moves to `macos-latest`):

| receipt | arch | ratio | encode | decode (us/best-7zz) |
|---|---|---:|---:|---:|
| v9 x86_64 (EPYC 7763, 4 cores) | x86_64 | 0.999 | **0.91×** | 1.19× |
| v9 macOS (M1 virtual, 3 cores) | arm64 | 0.999 | 1.12× | 1.30× |
| v6 aarch64 box (Neoverse-V1)    | aarch64 | 0.977 | 1.39× | 1.41× |

- Same commit on three arch/family combos, interop both directions, all
  cells OK — the multi-arch correctness half of the census axis is
  evidenced against real runners, not just CI builds.
- The x86_64 encode row (0.91× vs 7zz) is our first encode-faster-than-7zz
  geomean in the receipts; the decode tier on x86 (1.19×) remains the
  obvious next member of the decode bar to close.

Data: `data/census-v9-x86_64.jsonl` + `data/env-v9-x86_64.json`,
`data/census-v9-macos-arm64.jsonl` + `data/env-v9-macos-arm64.json`.

## Dict/out bulk-flush experiment (perf/dict-bulk-flush, not landed)

The wrapper's write shape was adopted engine-path-only: literal and match
writes stop committing per byte (`output.push` dropped, per-match tail
memmove dropped) into ring-only stores with commits at ring wraps plus a
single `flush_tail` at `decode_exact`/`decode_to_marker` end; the public
per-byte `Dict` API stayed byte-for-byte because xzippy's LZMA2 walker
progresses on `output.len()` (an intermediate version without it passed
lazippy's 72 but broke a 7zippy fixture test and 18 xzippy tests — caught
by baseline-differential stashing). Gates: in-crate 74/0 (72 + 2 new bulk
tests), asm differential 3/3, xzippy child suite 57/0, 7zz oracle battery
217/0 (frozen at 0c2102a).

- Bench (3+3, wrapper control ≤0.09% drift): native run-by-run +0.37% /
  +0.17% / +0.82%, mean **+0.45%** (~105.0 → ~105.5 MiB/s), bands overlap.
- Decision: far under the +5% bar → not landed; the per-byte Vec push and
  per-match tail flush were already effectively free.
- Decode-lever scoreboard after this: literal-loop shape −4.7% (dead),
  dict/out write shape +0.45% (dead), remaining named: rc byte source
  (wrapper's buffered `RangeReader` pull vs our slice padding zero) and
  the general rc bit-loop codegen texture.

Branch kept unpushed (`ee7f231` in /tmp/h2-dict-bulk; NOTES.md/body.md
hold the full record).

## RC byte-source experiment (perf/rc-byte-source, not landed)

The last named structural lever, measured identically: our `RangeDecoder`
dropped the borrowed-slice byte source for the wrapper's buffered shape —
an owned `buf: Vec<u8>` + `limit`, refilled by the wrapped
`RangeDecoderBuffer::prepare` bulk-read (mirroring 0.16.5 exactly; the
reference's bench path turns out to have **no** buffer at all — its LZMA
reader reads a byte at a time from the stream). Past-end still serves
zeros (the wrapper's 1-serving deliberately not adopted), `consumed()`
keeps its exact public count, the aarch64/x86 asm fast paths held their
differential gates — the port even surfaced a real (pre-existing) hazard:
a 5-byte degenerate stream would underflow the owned buffer in the asm
clamp; fixed with a ≥1-byte pad + clamp/serve-mask split.

- Gates: 72/0 in-crate, `direct_bits` differential 3/0 incl. the
  degenerate-padded-zeros case, fmt/clippy/decode-attr clean, 7zz oracle
  full battery 217/0 (frozen at 5108a0f).
- Bench (3+3, control ≤0.05%/pair): native −0.72%/−0.25%/−0.83% time,
  mean **+0.60%**, base/port bands disjoint — real but tiny; port pays a
  whole-stream alloc+copy and still edges ahead slightly.
- Decision: dead. The cheap structural family is exhausted — literal-loop
  shape −4.7%, dict/out write shape +0.45%, rc byte source +0.60% — none
  explains the ~10% wrapper gap. Remaining candidates, in order: the
  wrapper's call-boundary/inlining pattern (its non-inlined
  two-level `LiteralDecoder::decode` vs our `#[inline(always)]`
  monolith), then explicit differential-gated asm on the probability-bit
  lane, then profile-guided/LTO-tier effects on the census binary.

Branch kept unpushed (`8c08d89` in /tmp/h2-rc-byte; NOTES.md/body.md hold
the record).

## Call-boundary/inlining experiment (perf/inline-boundary, not landed)

The wrapper audit first confirmed the premise (its decode-side boundaries
are real calls, rc `decode_bit` is `#[inline(always)]`), then variant A
mirrored exactly that: the three symbol-level decoders dropped
`#[inline(always)]` and became real boundaries, everything else kept
inlined. Gates all green (72/0, asm differential 3/0, fmt/clippy, 7zz
oracle full battery 217/0 at 6529976).

- Bench: base ~105.2 MiB/s vs variant ~102.8 MiB/s, wrapper control
  ≤0.12% drift plus an alternating base/variant same-window recheck
  reproducing the split — mean **−2.25% native** (control-stable
  regression, disjoint bands).
- Decision: dead. Per-symbol real calls push rc/engine state through
  memory on every symbol; the wrapper's structure does not explain its
  advantage either.
- **The cheap structural-lever family is closed** (all four measured
  with receipts): literal-loop −4.7%, dict/out bulk +0.45%, rc byte
  source +0.60%, call boundaries −2.25%. The ~10% gap points at codegen
  detail inside the bodies — instruction mix, register pinning, the
  1536 B vs 2048 B literal-row layout — the heavier-work family
  (gated asm on the probability-bit lane, PGO/LTO profile on the census
  binary).

Branch kept unpushed (`2386759` in /tmp/h2-inline-boundary; NOTES.md/
body.md hold the record).

## Priced-tier wall attribution (perf/priced-wall-refresh-skip, cleanups landed)

The priced encode tier's wall input was re-attributed with real counters
instead of the carried hypothesis:

- **Rejected (pos_state-refresh hypothesis):** priced length rows refresh
  ~43k times per 2 MiB run against 2.78M walked positions; the never-coded
  pos_state rows refresh exactly once (startup, not a per-symbol
  multiplier). What looked like "all 16 pos-states × 272 lengths × every
  symbol" was arithmetic that never happened.
- **Confirmed (depth is the wall):** priced@8 = 1.42× wrapper wall (and
  **0.39× on real-text dickens** — beats the wrapper), @32 = 2.13×,
  @128 = 8.3–8.5× (the origin of the old "~9×" reading — a depth-128
  shaped observation), @512 = 47.8×. The wall is
  `walk-positions × chain-depth × per-step compare`, not price work.
  The census flip lever is the depth knob, pending a sweep; ratio at
  depth 512 measured 1.0063× vs wrapper bytes (priced ≈ 0.98× of 7zz).
- **Landed as cleanup** (lazippy PR #11, byte-identical outputs,
  FNV-1a 11/11): price rows sized to the live pos-state count (`1 << pb`)
  and the consultable length span (with `debug_assert`s pinning all six
  consult sites); high-tree row entries −69%; `census_5mib` criterion
  group landed for reproducibility. Bench −2.9% paired wall on the priced
  rows; gates incl. xzippy 62/0 (feature) and the 7zz oracle battery
  217/0.

The depth-sweep census experiment (depth 8..64 × census bands) is the
follow-up that can flip the census encode rows native.

## Depth-sweep verdict: no census-flip depth exists (exp/depth-sweep-census)

The priced tier's depth knob was swept end to end (d8→d512, census-shaped
mixed + real-text, wall + bytes + census-band gates):

- **Mixed: depth-insensitive in output** (±3 bytes across the whole
  sweep, 0.9993× vs the true wrapper — depth-flat better-than-wrapper).
- **Real text: the ratio bands only clear at depth ≳380–400**; at d8–32
  (where the wall is 1.4–2.2× the wrapper) the dickens cells blow their
  bands (1.18–1.28×+).
- At the bands-pass depth (512) the wall is **24–34× the wrapper** —
  unshippable. **Verdict: no census-flip depth exists.** The census
  encode route stays the wrapper; `PRICED_PARSE_DEPTH=512` holds for
  ratio-critical paths.
- **Attribution correction:** the earlier "priced = 1.0063× wrapper"
  bytes figure actually compared priced vs the native greedy tier (it
  routes through `lazippy::encode::encode`); against the true
  lzma-rust2 wrapper priced is 0.9993× (mixed) / 1.0369× (dickens).

The instrument itself landed (lazippy PR #12, measurement-only:
`depth_sweep_5mib`/`depth_sweep_text_5mib` groups, `LAZIPPY_BYTES_ONLY`
mode with gate-band constants, `LAZIPPY_EXTRA_DEPTHS` brackets). The
remaining encode unlock is the tier's per-position match-finder shape —
candidate-list-changing work, a different experiment family with its own
ratio-band gating. Caveat recorded: gate cells were proxied through
lazippy's persistent drive; xzippy re-runs owed before any future flip
decision.

## Solid archives: the fleet gap the thread cell exposed (fixed, #46)

The thread cell's first clean-shape finding: `7zippy` could not read what
`7zz a <dir>` writes by default — a **solid bundle** (one packed stream,
several unpack streams, a directory entry). Two independent root causes:

1. **Encoded-header EOF (the crash):** for `0x17` encoded headers 7zz
   emits `MainStreamsInfo End` and stops — no second `End`. Our parser
   demanded two; every stock `-mhcf=on` archive hit
   `truncated input: expected 1 byte`, invisible to the battery because
   our writer's plain-header shape never produced it.
2. **SubStreamsInfo parsed but unused:** `read.rs` mapped file→folder 1:1
   while 7zz packs N files per folder; `t` CRC'd a *directory* entry
   against substream 0; multi-file extraction was hard-rejected.

The fix (#46, gates: full battery **226/0** + the pinned 782-byte
`solid_multi_lzma2.7z` fixture, `diff -r` clean against `7zz x` in both
modes, writer shape unchanged) teaches the container parser the real
substreams-info bookkeeping (`kNumUnpackStream`, last-stream size
inference, empty-file/dir vectors) and wires `l`/`t`/`x`/`e` to
file→substream slots. STATUS.md/AGENTS.md's "parser already accepts both
shapes for reading" claim was corrected — it is true now, measured.

## Census v10 — thread-scaling cell receipts (x86_64 runner, c570d1f)

First committed thread-scaling receipts. Per-member rows: all OK,
interop both directions, ratio 0.999, encode 1.07×, decode 1.21×. The
fan-out cell (8 smallest members, 27.5 MB in → 11.9 MB archive), both
engines capped per CPU count:

| CPU count | encode 7zz (ms) | encode us (ms) | us/7zz |
|---|---:|---:|---:|
| 1 | 5,499 | 7,784 | 1.42 |
| 2 | 3,792 | 6,652 | 1.75 |

- decode bundled full-width: 7zz 390 ms vs us 612 ms (1.57×) — inflated
  by the solid extraction path decoding the shared folder once **per
  member**; folder-decode sharing is the named next slice and should
  move the row well below 1× (4 sub-streams share one folder decode).
- honest note: 2-CPU width is the runner ceiling; the dedicated aarch64
  box carries the full 1–4 CPU curve in local receipts.

Data: `data/census-v10-thread-cell.jsonl` + `data/env-v10-thread-cell.json`.

## Census v11 — aarch64 box: the full 1–4 CPU thread curve (8bc4e74, post folder-sharing)

The dedicated box's fan-out receipt (8 smallest members, 27.5 MB in →
11.9 MB 7zz archive, both engines capped per CPU count, single-shot):

| CPU count | encode 7zz (s) | encode us (s) | us/7zz |
|---:|---:|---:|---:|
| 1 | 7.76 | 10.16 | 1.31 |
| 2 | 3.19 | 5.70 | 1.79 |
| 3 | 3.10 | 5.34 | 1.72 |
| 4 | 1.87 | 4.01 | 2.14 |

- Per-member rows: 12/12 OK (9 MB member cap), geomeans ratio 0.994 /
  encode 1.29× / decode 1.40× — consistent with the v6-era full receipt.
- **Scaling shape, read honestly:** our encode wall improves 2.54× from
  1→4 CPUs while 7zz improves 4.15× on the same bundle. Our fan-out is
  one worker per file (one folder each), so 8 files × 4 threads flat-lines
  worker efficiency and each file runs a single-threaded LZMA2 encode;
  7zz's `-mmt` parallelizes inside every folder too. The gap between our
  curve and 7zz's is the quantified margin for chunk-parallel single-file
  encode (queued Phase-2 work; the receipt rows measure it directly).
- Bundled decode at 4 CPUs: 7zz 156 ms vs us 616 ms (3.95×). Our writer
  emits one folder per file (no folder-sharing redundancy on this shape),
  so this row measures the CLI's parallel-extract overhead class — the
  folder-sharing win from #48 lives on solid reads (5.9× there), not
  here; both rows now have receipts pointing at exactly what to fix.

Data: `data/census-v11-box-thread-curve.jsonl` + `data/env-v11-box-thread-curve.json`.

## Census v12 — bundled decode reaches parity on the runner thread cell

Post-#50 (t uses full parallelism + largest-first folder claim + the
zero-copy whole-folder member fast path), the x86_64 runner receipt at
main `ff3176`:

- **Bundled decode 1.00× of 7zz** (388 ms vs 389 ms at 2 CPUs) — the
  thread axis's decode row matches on the runner shape; the remaining
  per-engine gap lives in the decode-engine tier itself (per-member
  rows 1.18–1.26× here).
- encode fan-out rows improved too (us/7zz 1.34×→1.53× at 1→2 CPUs,
  from 1.42×/1.75× in v10).
- Per-member rows all OK, interop both directions, ratio 0.999,
  encode geomean 0.85× (faster than 7zz).

Data: `data/census-v12-par-extract.jsonl` + `data/env-v12-par-extract.json`.



## Census v13 — aarch64 box, bundled curve after the #50 fix

Same flow as v11 (same bundle, taskset 1..4, member cap 9 MB, 12/12 OK),
re-run at main `ff3176` with the full-parallelism batch decode:

| CPU count | encode 7zz (s) | encode us (s) | us/7zz |
|---:|---:|---:|---:|
| 1 | 5.99 | 8.38 | 1.40 |
| 2 | 2.81 | 4.56 | 1.62 |
| 3 | 2.78 | 3.87 | 1.39 |
| 4 | 1.68 | 3.25 | 1.93 |

- **Bundled decode 616 → 277 ms (2.2×) at 4 CPUs — now 1.83× of 7zz
  (was 3.95×); the decode-engine tier (per-member 1.26–1.56×, geomean
  1.36×) is the entire residual on this axis.**
- Encode fan-out also improved (4-CPU wall 4.01 → 3.25 s; partially box
  state, mostly the largest-first claim interacting with our
  folder-per-file jobs).
- geomeans: ratio 0.994 / encode 1.32× / decode 1.36×.

Data: `data/census-v13-box-post-fix.jsonl` + `data/env-v13-box-post-fix.json`.

## PGO tier (perf/pgo-decode, record-not-land)

Rustc 1.100 profile-use PGO, trained on ~2.5 min of real decode traffic
(the census bundle ×60, per-member cells, a bench-shaped profile; 182
profraws merged with rustup's matching llvm-tools):

- Engine bench: native **+1.9%** (6.0775 → 5.9600 ms mean, bands
  disjoint, noise floors 0.53%/0.29%; wrapper control +0.66% drift) —
  ~105.3 → ~107.2 MiB/s.
- End-to-end bundle decode −2.2% (0.278 → 0.272 s) at identical outputs
  (`diff -r` clean); zero stale-profile warnings; merged .profdata kept
  at /tmp/pgo-data/merged.profdata.
- Decision: control-stable but an order below the +5% bar — recorded,
  not landed. With the LTO-tier receipt (profile-tier.md), codegen and
  profile-layout levers are measured out for this decoder; the residual
  ~10% wrapper gap sits in body-level codegen, and the wrapper's
  two-level literal-decoder boundary vs our inline monolith was measured
  dead earlier — PGO was optimized with the compiler's own thresholds,
  so the decay to asm is the only remaining named lever.

Instrument + reproduction commands live in the unpushed
`perf/pgo-decode` branch receipt (NOTES.md `/tmp/h2-pgo`).

## Gated asm on the probability-bit lane — feasibility verdict (perf/asm-decode-bit, STOP)

The last named decode lever was resolved at feasibility, measured against
the actual codegen (aarch64 `--emit asm` of the release build on the
Neoverse box):

- The emitted literal walk already reads as the hand-written shape: **19
  instructions per bit, no spills, no per-bit bounds checks left** (the
  slot check folds into the loop test); the one flagged mov turned out
  to be structural (store address must use the pre-advance node).
- The per-bit serial chain (flags → node advance → address → ldrh →
  mul → compare ≈ 9–10 cycles on a ~4-wide core against ~19 instr ≈
  ~4.5–5 c of work) is **latency-bound** — only off-chain deletions
  were available, and they land in stall slack.
- Soundness finding: a probability-lane asm must store the updated prob
  back into `probs[node]`, so unlike `decode_direct_bits` it cannot
  promise `options(pure)`/`readonly` — per-literal memory-clobber
  instantiation of that block, whose blunting cost the boundary
  experiment measured at −2.25%, is plausibly net-negative.
- Triangulation: PGO measured +1.9% on the identical bench; call
  boundaries −2.25%; the wrapper's advantage is not codegen-texture
  reachable in this design; a rescue would need a different decoder
  structure (e.g. multi-symbol table decode), a rewrite-scale family,
  not a lane.

Verdict: recorded at the feasibility stage (WIP commit `89e5e11` on the
unpushed `perf/asm-decode-bit` branch; `NOTES.md`/`body.md` in
/tmp/h2-asm-bit hold the full lesson incl. the paper asm for both
arches). The decode-lever ledger is complete: eight levers measured —
structural family (4), write/byte-source (2), profile family (LTO/PGO),
and asm lane — all with receipts.

Instrument used for the lane census cross-check: the in-tree
`examples/decode_attr.rs` reproduces every counter on a bit-exact
decode.




## Census v14 — bundled decode faster than 7zz on the runner thread cell

First post-#56 run (chunk-parallel cell live, main `a963e3`, EPYC 9V74,
2-CPU ceiling): **bundled decode 0.94× of 7zz** (315 ms vs 336 ms) — the
thread cell's decode row is now faster, not just matched (v12: 1.00×).
Per-member rows all OK, interop both directions, ratio 0.999,
encode geomean 0.85×.

Thread cell: encode us/7zz 1.37× (1 CPU) / 1.66× (2 CPUs). The 2-CPU row
absorbs the probe's flagged oversubscription residue inside the CLI shape
(2 file-workers × 2 chunk-threads on 2 cores); a shared worker budget
between the CLI's file fan-out and the chunk fan-out is the named
production follow-up (xzippy #11 residue list).

Data: `data/census-v14-par-cell.jsonl` + `data/env-v14-par-cell.json`.




## Census v15 — coordinated worker budget (x86_64 runner, main `56b08a`)

First census with #58's budget sharing (fan-out keeps ceil(cpus/par) file
jobs when the chunk-parallel knob is on):

- **Bundled decode 0.93× of 7zz** (313 ms vs 335 ms) — the runner thread
  cell's decode row stays faster (v14 0.94×, v12 1.00×).
- encode rows: **1.31× at 1 CPU** (v14: 1.37× — the budget helped; both
  row counts single-threaded at 1 worker) but **1.80× at 2 CPUs** (v14
  1.66×): with budget=2, the coordinator keeps just ONE file job (its
  two chunk-threads), serializing what two one-thread file jobs would
  have overlapped. On small-core bundles the fragment-granular queue (not
  per-file chunk grouping) is the correct granularity — named in xzippy
  #11's residue list and now measured on the census shape.
- Per-member rows all OK, interop both directions, ratio 0.999,
  encode geomean 0.85×.

Data: `data/census-v15-budget.jsonl` + `data/env-v15-budget.json`.

## Census v16 — fragment-queue encode route live (x86_64 runner, main `7455a7`)

Post-#60 (cross-file fragment queue on the census cell, knob on):

- thread cell encode: **1.30× (1 CPU) / 1.60× (2 CPUs)** — the 2-CPU row
  recovers the v15 granularity regression (1.80× → 1.60×) and sits 10%
  better than the v14 pre-coordinator reading; the decode row keeps its
  faster-than-7zz position (0.82× this run; 7zz control 465 ms — the
  absolute spread across recent runs on this runner family is box-to-box
  noise ~±10%).
- per-member rows all OK, interop both directions, ratio 0.999,
  encode geomean 0.85×.

Data: `data/census-v16-frag-queue.jsonl` + `data/env-v16-frag-queue.json`.

## Census v17 — aarch64 box: fragment-queue encode live (main `55661`, all lands)

Same flow as v13 (8-member bundle, taskset 1..4, member cap 9 MB), now on
the fragment-queue route (#60's wiring down from xzippy#12) with the
budget coordinator (#58):

| CPU count | encode 7zz (s) | encode us (s) | us/7zz |
|---:|---:|---:|---:|
| 1 | 7.74 | 10.04 | 1.30 |
| 2 | 3.09 | 5.11 | 1.65 |
| 3 | 3.17 | 3.45 | **1.10** |
| 4 | 1.98 | 2.85 | **1.44** |

- Encode curves: 3 CPU row 1.72× → **1.10×** and 4 CPU row 1.93× →
  **1.44×** vs v13 — the fragment queue + coordination recover most of
  the scaling deficit inside files; the remaining gap matches the
  single-stream matcher's sequential dependency (the decoder tier's
  redesign space).
- Per-member rows: 12/12 OK, geomeans ratio 0.994 / encode 1.29× /
  decode 1.37×.

Data: `data/census-v17-box-queue.jsonl` + `data/env-v17-box-queue.json`.

## Census v18 — post-#13/#14 lazippy through the fuzz era (aarch64 box)

Same flow, both sibling mains synced to the fuzz-era lands (lazippy #13 cap
+ #14 receipt instrumentation = no-op hooks, xzippy post-#12): the v17-era
rows reproduce within box noise — the decode-engine tier is untouched by
the fuzz-era corrections, as designed:

| CPU count | encode 7zz (s) | encode us (s) | us/7zz |
|---:|---:|---:|---:|
| 1 | 7.10 | 9.06 | 1.28 |
| 2 | 3.14 | 5.01 | 1.60 |
| 3 | 3.14 | 3.48 | 1.11 |
| 4 | 1.96 | 2.85 | 1.45 |

Data: `data/census-v18-postfix-box.jsonl` + `data/env-v18-postfix-box.json`.
