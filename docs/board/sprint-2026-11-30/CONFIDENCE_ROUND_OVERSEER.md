# CONFIDENCE-ROUND OVERSEER — the family sweep over the 8 per-crate confidence audits

Date: 2026-12-09 · box: aarch64 Neoverse **V1** (cpu part `0xd40`), 4 cores
(`/proc/cpuinfo` — this is the same box the fleet `/tmp/jz-fleet/bench.lock`
discipline runs on).

Inputs read for this receipt: the eight `jza-*` tmux capture panes; the eight
sibling audit clones' `study/confidence-audit-*.md`; the umbrella
`STATUS.md`, `DECODE_LEDGER.md`, and `docs/board/sprint-2026-11-30/data/`
(every `census-v*.jsonl` + `env-*.json`, recomputed with a strict
thread-1 pairing: ours/7zz medians per (corpus, level), geomeaned).
**Read-only outside this clone:** none of the eight audit repos was
modified; their state is whatever their own PRs carried.

## 1 · Process audit — per agent

Every one of the eight agents **actually measured** matched-settings grids
(vendored depth-1 competitor builds behind a bench-only `ffi-anchor` feature)
rather than citing prior receipts. Load discipline: all eight held
`/tmp/jz-fleet/bench.lock` every measured run (jza-xz's receipt quotes the
loop form `while ! mkdir … ; do sleep 60; done` — correct; the other seven
receipt the same lock). Box wobble was handled four different ways
(xz: reps-21 quiet re-run; bz: burst-row annotations; pp: reps-15 focused
re-measure; lz: two-window corroboration) — see the process asks below.

| agent | crate | measured (not cited) | matched settings | load handling | inventory vs the brief |
|---|---|---|---|---|---|
| jza-lz | lazippy | ✅ C-leg grids (`benches/competitors.rs`, FNV receipts, 2 windows) | ✅ dict/props-matched decode; per-engine parse knobs receipted | ⚠️ two-window wobble ±5–10%, both-window sign check stated | ✅ 7-Zip SDK C + arm64 `LzmaDecOpt.S`, p7zip, liblzma 5.6.4, lzma-rs (carried, unmatched), lzma-rust2 ×2 |
| jza-xz | xzippy | ✅ 16-stream decode grid + 12-member encode grid + quiet re-run | ✅ SAME-stream decode; encode at census dict, level-5 ladders | ✅ contested window 1 re-run at reps 21 in quiet window | ✅ 7-Zip C enc+dec, arm64 asm, xz 5.6.4; zstd chunking as citation |
| jza-gz | gzippy | ✅ 1,065-row TSV grid + 1,211-row corroboration | ✅ subprocess arms for zlib-class routes (fork constant paid by all) | ✅ lock held; sub-5% band treated as tie | ⚠️ libdeflate/isa-l/zlib-ng/zlib/miniz all benched; **deflate64 row lacks the 7-Zip C decoder leg** (the brief's "7-Zip C+asm"); pigz/rapidgzip/zopfli receipted as out-of-scope stays |
| jza-bz | bzippy2 | ✅ locked med-of-5 grids + CLI process-wall cross-check + byte gates | ✅ block-size-class match (-6/600k), cross-verified against a 7zz built from the same vendor | ✅ burst rows annotated per engine | ✅ bzip2 1.0.8, bzip3 1.5.5, 7-Zip 26.06, libarchive 3.8.11 |
| jza-pp | pippyzippy | ✅ reps-9 grid + reps-15 focused re-measure of flagged cells | ✅ order/mem pinned; allocation inside the timed region for all legs | ✅ three noisy A0 cells re-checked at reps 15 (sao/x-ray/photo settled 0.958–0.971×) | ✅ 26.06 C, 2017 var.H h17, ppmd-turbo (claim verified), ppmd-rust 1.4+1.5.2; brief's phantom names resolved 404 |
| jza-jz | jumpzippy | ✅ 144-cell grid under lock (41/21/11 reps) | ✅ fresh-state whole-section protocol both directions | ✅ single locked window, same-protocol legs reproduce to ±0.01 | ✅ 7-Zip 26.06 converter registry + xz 5.6.4; SIMD-BCJ absence verified by tree inspection |
| jza-dz | deltazippy | ✅ med-of-15 and med-of-21 passes, agreeing in noise | ✅ same-buffer in-place refresh inside every leg | ✅ fleet lock, 2 passes | ✅ 7-Zip `Delta.c` + liblzma delta (xz 5.8.5); no SIMD variants in either tree |
| jza-ae | lockzippy | ✅ two full grid passes, taskset-pinned | ✅ same record/KDF message, byte identity pre-timing | ✅ 2 passes under the lock | ✅ OpenSSL EVP (armv8 row), mbedTLS AES-CE, tiny-AES |

**Honest open rows the round leaves standing** (receipted with mechanisms,
do not re-drill without the owners): lz decode vs 7-Zip C/asm (+6–14%), lz
encode mixed vs 7-Zip C (+26.4%) / liblzma (+6.6%) + the priced parser wall
(1.20–2.60×), xz encode walls (1.289–1.402×), gz dec-deflate vs libdeflate
(−54.7%) with the aarch64-fallback mechanism named, bz2-vs-bzip3 periodic
(3.1–3.3×, LZP — format-fixed NO-GO), ppmd encoder residual (+2.5%) and
run-shape walls (+9–50%), aes CBC encrypt vs OpenSSL (×1.40, RustCrypto
`cbc` batch limit — landed zero-copy entries reduce it, upstream contribution
recorded).

Process verdict: **no agent's receipt lacks a measurement; no load change
went un-receipted; every brief-named known-strong anchor above is benched.**
The flagged items below are process-quality errata, not fake benchmarking.

## 2 · Family-ledger cross-check — what the raw rows say

Method: every `census-*.jsonl` row paired per (corpus, level, thread=1),
ours/7zz medians, geomeaned. Every lane claim in the v24 corrected standing
table reproduce from `census-v24-corrected-rank.jsonl` within noise —
**except the bzip2 row, which contradicts its own file by 0.30×**:

| lane | claimed (receipt) | recomputed raw (strict t=1) |
|---|---:|---:|
| deflate | 0.633 | 0.626 |
| deflate64 | 0.719 | 0.713 |
| ppmd | 0.966 | 0.955 |
| lzma | 1.097 | 1.077 |
| lzma2 | 1.080 | 1.075 |
| bcj_x86 | 1.091 | 1.071 |
| aes_lzma2 | 1.113 | 1.111 |
| **bzip2** | **1.164** | **0.863** |
| chain_bcj | 1.107 | 1.102 |
| chain_arm | 1.129 | 1.128 |
| delta | 1.148 | 1.148 |
| chain_delta | 1.165 | 1.156 |
| encode lzma (raw wall) | 0.583 | 0.583 |
| decode bundle threadscal t=4 | 1.23–1.67 | 1.230 (v24) – 1.638 (v21) |

### F60 — the bzip2 standing row contradicts its own census file

- Raw pairs (v24): ooffice 160.8 vs 183.7 ms, reymont 188.5 vs 198.0, armexe
  33.0 vs 45.3. **Ours is faster on every member.**
- Timeline across five receipts: v20c 0.876, v21 0.879, v23 0.874, v24
  0.863, v25b 0.862 — **ours-under from the moment bzippy2#2's native
  decoder boarded** (v19/v20 wrapper-era rows still read 1.31–1.32, fine).
- Yet the standing table (in `receipt-v24-corrected-rank.md` → STATUS.md →
  `DECODE_LEDGER.md` "cut bzip2 to 1.17×" and the current-focus row
  "bzip2 ~1.16 THP-bound walker") carries 1.208 → 1.196 → 1.164.
- Corroboration inside this round: the bzippy2 audit's own receipt measures
  7-Zip tie at process wall (1.02×) and cites the bundle census at
  0.83–0.88× ours-under — the agent is right; the umbrella's stale row
  understates a family win and pins the top of the "range-coder band
  1.08–1.17" on a lane that is not range-coded.
- Same era, confirmed by v26: after xzippy#19 the lzma2-only lane stands
  1.075 → 1.000 (crossover), chain_arm 0.997, chain_bcj 0.984 — the
  standing band should read from v24–v26 raws, not from v21 rows
  inherited wholesale.

Fix crank: recompute every standing lane row mechanically from its JSONL
(the receipt table must not exist without a recompute assert); correct the
three carriers (v24 table, STATUS current-focus, DECODE_LEDGER F50 second
floor) and re-issue the standing rule from v24–v26: the range-coder band is
1.00–1.15 (lzma2 at parity; chains at or under it), deflate/deflate64/bzip2/ppmd
all ours-under, remaining encode wall rows unchanged.

### F61 — the encode bundle "thread-matched 1.21–1.24×" band quotes single-thread cells

`encode_threadscal_*` raw cells (v21/v23/v24, 8-file bundle):

| t | ours /7zz ms (v24) | ratio |
|---|---|---|
| 1 | 10221 / 8448 | 1.21 |
| 2 | 5317 / 3466 | 1.53 |
| 3 | 3610 / 3283 | 1.10 |
| 4 | 2959 / 2015 | 1.47 |

At thread-matched ≥2 the bundle-encode residual is **1.47–1.53×**, not
1.21–1.24×. The receipt's band is the t=1 (single-worker) cell labeled as
the thread-scaled row — this is F54's exact class (a qualification not
carried by its data). Decode-side thread cells are honestly quoted
(1.23–1.67 across v21→v24); the encode side needs the same treatment in
STATUS/ledger wording.

### Smaller errata observed this round

- **Box identity**: the fleet box is part `0xd40` = Neoverse **V1**;
  `confidence-audit-lockzippy.md` titles it "Neoverse-V2" (and contrasts the
  v20 census "on a V1 box" — same box); the bz receipt cites its 0.83–0.88
  census receipt as measured on a "Neoverse-V2 box" (same fleet box). The
  pp and jz receipts label V1 correctly. Crank: every receipt ends in a
  box-identity footer (cpu part + kernel + core count), verified not typed.
- **Stale citation in the jumpzippy audit**: the inventory quotes the
  end-to-end chain lane at the pre-v25 band (1.376–1.383×; "census v24 band
  1.080×") as the answer to the BCJ-lane question; v25 landed bcj_x86 1.041 /
  chain_bcj 1.059 and v26 landed chain lanes 0.984–0.997 ours-under. Not a
  verdict error (no slower row), but the receipt's evidence trail is one
  generation stale.
- **Secrets of the corpora root**: the pp receipt claims winexe.exe is
  unavailable because "squishy 403s it and no sibling keeps a copy" —
  `/tmp/7zippy-corpora/squishy/winexe.exe` is on this box (the census
  corpora root) and the xzippy audit's own 12-member grid used it. The
  1-MiB PPMd grid silently ran on 12 members, not 13, over a false-absence
  claim. Crank: before declaring absence, check the box's census corpora
  root and the MANIFEST pin (squishy.jackdanger.com is gotcha-ridden; keep
  the pinned file next to the corpus rather than re-fetching).
- **Anchor-pin skew across the eight audits**: 7-Zip 25.01 (lz, xz) vs
  26.06 (bz, dz, pp, jz); xz 5.6.4 (lz, xz, jz) vs 5.8.5 (dz) — and 5.8.x
  carries a 2026-12-03 revision of the x86 converter (GHSA-6237-3fq8-r2hg),
  which jz receipts but nobody benches. Same class: intra-round pins should
  not differ; receipt the deviation or re-run on the newer pin.
- **gz's "deflate64: the only audited vendor"**: sentence is false at
  family level — 7-Zip's CDeflate64 decoder is the family census'
  deflate64 oracle (raw rows: ours/7zz 0.713–0.729 ours-under, matching the
  audit's +57.5% vs infback9). The audit's whitespace is fine; the sentence
  inherited the missing competitor.

## 3 · Family-wide blind spots (the crank list)

1. **Chain folder end-to-end ownership** — nobody owns BCJ/Delta+LZMA2-one-folder
   walls. The lane moved 1.37 → 1.05 → 0.98 (ours/7zz) across v25/v26 with no
   single owner tying jumpzippy#2 + xzippy#19 + umbrella hops to the census
   states, and the jumpzippy audit — the crate that owns the filter — cited the
   stale band. Every lane needs a named owner that re-verifies harness-vs-census
   agreement at each landing (see 3e), else per-crate audits answer end-to-end
   questions from receipts that have already expired.
2. **Container/bundle decode scheduling** — the threadscal rows are the only
   thread-scaling decode evidence (v21 1.64 → v24 1.23 at t=4 on the box), and
   eight agents on one box produced exactly one row per thread. 7zz's
   container-chunked decode of a single-folder archive vs our folder-parallel
   route at matched widths is still the unmeasured residual the ledger names
   ("per-folder one-worker decode vs 7zz's container chunking"), and xzippy §C
   receipted the decode-fan-out basis (chunk reset semantics) without a
   prototype compare. That is a cross-crate (umbrella + lazippy) lane no
   sibling audit can see; it needs an umbrella-owned slice.
3. **Census box conditions** — every confidence-audit box (8/8) ran on
   aarch64 Neoverse V1; the x86_64 census legs are v5–v8-era (2026-11),
   macOS-arm v9-era. Conclusions whose verification moves on x86 are riding
   aarch64 reads: dz's deferred SSSE3 port, gz's x86 anchors as "the
   shipped-form authority", lz/xz's x86-specific encode levers (7-Zip asm
   decode legs are x86-only variants there). Crank: re-run the census across
   both archs before the next standing-rule round, and compute the two archs'
   ceilings separately — the family currently states one band for two runners.
4. **Weak-token bootstrap skips** (GLM-5.3-flash traits observed today):
   none of the eight audit PRs updated the umbrella's STATUS.md or
   `DECODE_LEDGER.md` (the fleet's own "checkbook"): the standing tables still
   cite pre-round numbers and one of them (bzip2) is contradicted by its own
   raw file. Landing condition for every audit PR: a sibling-STATUS row plus a
   sync'd umbrella ledger note. Byte-identity alive beyond fixtures was
   honest everywhere (round-trip + cross-engine digest gates), keep it as a
   gate — it is the reason the F5x/f6x fix families did not drift.
5. **Harness-vs-census agreement must be a lane-level invariant** — the
   lanes: lzma2 disagreed by ~23% (stream FFI grid 0.77× vs census 1.075×)
   until v26 collapsed it to 1.00; nobody owns that reconciliation. lanes
   agree today: deflate, deflate64, bzip2 (once F60 lands), delta, aes,
   bcj/chain_lzma2 (post-v26). **Disagrees in sign: ppmd encode** — the
   pippyzippy audit measures +2.4% vs the 26.06 C at codec level while the
   v27 census carries ENCODE 0.992× ours/7zz; neither receipt reconciles the
   envelope (thread budget / level ladder / archive-overhead). Crank: a
   rolling lane × (harness, census, Δ) table under `docs/board/`, updated by
   the owner of each landing — a lane may not stand in two receipts with
   opposite signs.
6. **The checkbook is one edit behind the fleet** — beyond F60/F61: no
   umbrella row exists for the confidence round itself (eight PRs,
   2026-12-08: lazippy/laz23-family decode margin, xzippy#21, gzippy#494,
   bzippy2#4, pippyzippy#1, jumpzippy#4, deltazippy#1, aeszippy#4). The
   family's standing result is already stronger than the tables say: at
   thread-matched 1, archive-level decode ours/7zz post-v26 reads
   ≤1.00 lzma2/chain_arm/chain_bcj and <1.00 on every other lane except
   the range-coder band members currently flagged.

## Standing verdict

The confidence round's per-crate process is sound: eight genuine measured
grids, matched settings, fleet-lock discipline, byte-identity gates
everywhere, an honest slow-row receipt everywhere a row exists. Two ledger
errata the round surfaced in the umbrella's own standing tables (F60 bzip2
direction, F61 thread-matched quoting), five smaller ones (box identity
×2, one stale citation, one false absence claim, pin skew, one misstated
inventory sentence), and a family-owned crank list where the audit's value
is greatest: chain-lane ownership, the decode fan-out prototype, the
cross-arch re-census, and the lane-agreement table.

## Method footnote (overseer's own verification, replayable)

```
# per-lane strict thread-1 pairing (the check above ran twice, stable):
python3 - <<'EOF'
import json, math, glob
for path in sorted(glob.glob('docs/board/sprint-2026-11-30/data/census-*.jsonl')):
    pairs = {}
    for r in map(json.loads, open(path)):
        k = r.get('kind','')
        if r.get('status')!='ok' or 'ns' not in r: continue
        if r.get('thread') not in (1,None): continue
        for side in ('_us','_7zz'):
            if k.endswith(side):
                pairs.setdefault(k[:-len(side)] or 'lzma2',{})[side]=r
    ratios=[d['us']['ns']/d['7zz']['ns'] for d in pairs.values() if len(d)==2]
    if ratios:
        g=math.exp(sum(math.log(x) for x in ratios)/len(ratios))
        print(f"{path.split('/')[-1]:45s} n={len(ratios):2d} geomean={g:.3f}")
EOF
```
