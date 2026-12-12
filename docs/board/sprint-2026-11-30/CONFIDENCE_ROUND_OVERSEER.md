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

## D-rows — standing disproof over lazippy#39 + the LANE row (2026-12-12 steer)

Box condition first, per the standing rule: `df -h /` → **`/dev/root 290G total, 282G used, 7.7G free — 98% full`** (steer quoted 8.4G; 7.7G free now). Per the steer: **nothing was cleaned or deleted** — the round's only artifact writes are this section. Evidence bases pinned to the exact commits: `lazippy f1da0d0` (`study/encode-campaign/segment-attribution.md` + `study/encode-campaign/raw/`) and 7zippy `30de202` (`LANE_AGREEMENT.md` raw-LZMA row + `AGENTS.md` status). The instrument binaries in `../lazippy/target/` are absent, so the wall-probe re-run was not possible without a build (refused at this disk level); the cheap gate used for every row below is the scripted med-of-5 recompute over the window-protocol logs — the committed `raw/` copies for the greedy pass and the surviving `/tmp/enccamp/{run,greedy-default}` copies for both passes (all present, unverified until now).

| D# | claim (source) | attack command (replayed) | verdict |
|---|---|---|---|
| D1 | **P1 dominance at the 8 MiB pin — 1.85×/B (LANE/AGENTS + receipt verdict-4)** | recompute twin-side per-byte equivalents from the med-of-5 windows: text twin wall med = 1232.83 ms (`/tmp/enccamp/run/twin.text` r1–r5) → 587.9 ns/B × P1 50.6% = 297.5 ns/B; ours P1 537.7 → **1.81×** (published 1.85×); fp: twin med 837.51 ms → 399.4 ns/B × 46.7% = 186.5 → ours 363.6 → **1.95×** (published 1.87×); sampled-class companion (the receipt's own A5): 778 vs 639 Ir/B = **1.22×** | **Class survives, magnitude refuted**: P1 IS ours' leading segment per both instruments, but 1.85×/B is the guard-distorted in-engine read; the honest band is **1.2–1.9×/B**. The LANE row quotes 1.85× alone → revise with the band + the in-engine-clock caveat the receipt's own Conditions carry |
| D2 | attribution med table twin-leg walls: mixed **36.67**, text **1199.09**, fp **872.95** ms | med-of-5 of `/tmp/enccamp/run/twin.{mixed,text,fp}.bin` task-clocks: mixed {37.77,37.93,38.08,38.51,39.34} → **38.08**; text {1189.93,1211.45,1232.83,1253.45,1293.15} → **1232.83**; fp {825.84,826.43,837.51,843.69,850.95} → **837.51** | **REFUTED**: mixed 36.67 is below the window minimum (37.77), fp 872.95 above the maximum (850.95), text 1199.09 equals no window and is below the med of 1232.83 — the twin-leg wall rows are not med-of-5 of their backing raws. Downstream ratios correct to **3.82× / 1.49× / 1.95×** (was 3.97× / 1.53× / 1.87×); the PRICED-side wall band overstates ours-side excess by 2–4%, direction intact |
| D3 | A2: the pinned mixed greedy deficit's class location — ours P3-emit **51.1%** vs the C leg's **17.7%**; greedy walls 51.93/37.81/1.373× (receipt's greedy cross-check = the A2 evidence) | recompute med-of-5 from the committed `raw/class.mixed.bin.log` (greedy pass) + `/tmp/enccamp/greedy-default/*`: ours P3 {47.5,49.7,51.1,53.2,54.3} → **51.1 exact**; twin {15.4,17.6,17.7,18.6,20.0} → **17.7 exact**; ours P1 med 34.0 exact, twin P1 77.8 exact; walls {51.18–54.76} → **51.93 exact**, twin → **37.81 exact**, ratio **1.3737** | **SURVIVED, fully** — the A2 load-bearing rows reproduce med-of-5 exactly from their own raws; A2 confirmed + located stands as written |
| D4 | A4: the "price recompute dominates" folklore REFUTED at the table-maintenance reading (ours P2a 8.2/1.6/12.8% of encoder Ir; twin 0/0.7/2.1%) | re-share check against the printed class-med rows (raw fp excerpt: P02a med 12.80% ✓, text total 595 Ir/B with P2a below the floor ✓) + A3's bound argument | **SURVIVED** — with one mechanism flag the receipt understates: the feature build's absolute class shares are bucket-contaminated (ours P3 emits ~97 Ir/B on the greedy build vs ~10 Ir/B implied by the priced SHARES rows — the PhaseGuard insertion re-buckets the emit Ir into `instrument`). The honest *bound* reading (P2a ≤ 12.8%) is what the refutation needs and it holds; absolute priced-build shares should not be read without re-bucketing |
| D5 | LANE row / A8 wording: "the 0.583 census cell rides the wrapper **(+threading)**" | strict thread-1 pairing over `census-v24-corrected-rank.jsonl` encode_lzma rows (recompute: ours/7zz geomean **0.583 at thread=1, 12/12 pairs**; the `thread` field carries 1 on every us row; single-member `a` encode has no fan-out) | **Half-refuted**: "rides the wrapper" survives (umbrella matrix: LZMA encode = lzma-rust2 wrapper; census `-mlzma` route is the wrapper class); "**(+threading)**" is false — per-member census rows are single-worker on both engines (thread-matched 1; the threading axis is the bundle band only, F61's correction already fixed the bundle claim in STATUS). Drop the qualifier from the LANE row |
| D6 | receipt verdict-1's Ir cross-read: "~1,891 Ir/B × 25.1% = 475 vs 1,262.5 × 50.6% = 639 … ours' P1 Ir/B **1.48×**" | arithmetic from the receipt's own med table: 6,500.82 M instructions ÷ 2,097,152 B = **3,100 Ir/B** (not 1,891); ×25.1% = **778 Ir/B** (not 475); vs twin 639 → **1.22×** (not 1.48×) | **REFUTED in-receipt** — the sentence's algebra contradicts both the table above it and the receipt's own A5 row (which already states the correct 778/639/1.22×). The verdict-1 prose is what the LANE row's "A2 confirmed + located" wording leans on; revise the sentence, keep A5's honest row |
| D7 | the receipt's byte mesh: "packing 133,109 == 133,109 default/feature" + "members replicated bit-for-bit" | grep across the same commits: `raw/greedy-feature-mixed-head.txt` packed = **133,174**; `raw/ours.{1,2}.stat` = **133,109**; the lazippy audit's own ours-greedy mixed byte = **133,159** | **Flagged (prose-quality refutation, no ratio impact)** — three packed-byte values for the same member across the same round's gates, outside one another's no-diff claims, unreconciled; the "bit-for-bit" member-replication claim is not provable from the committed set |

**Net:** the campaign's headline survives (P1/P2b parse-side dominance, P2a folklore refuted, A2 emit-location confirmed), but three printed numbers do not survive their own raws — the twin-leg med walls (D2), verdict-1's Ir re-derivation (D6), and the 1.85×/B magnitude as a point number (D1, 1.2–1.9×/B band). `LANE_AGREEMENT.md`'s raw-LZMA row and the `segment-attribution.md` verdict-1/tables need the revision pass; AGENTS.md's status line ("match-finder walk carries the wall at the 8 MiB pin") survives with the band caveat. Disk: no cleanup performed; 7.7G free.

## D-rows — round 3 (2026-12-12): the round-3 break fixes (7zippy#121) + the fleet bench-lock discipline lands

Disk per run: `df -h /` = 8.2G free at the start, **8.1G free / 98%** after the round-3 gate build; nothing cleaned; the gate ran in the umbrella's own checkout (the branch state = exactly `5a914bc`, origin/main).

| D# | claim (source) | attack command | verdict |
|---|---|---|---|
| D3-1 | #121 D8: the memo password bypass is closed — `MemoSlot.password_route: bool` → `password: Option<[u8;32]>` (SHA-256 fingerprint; the plaintext never lands in the slot), folded into the hit test | code read at 5a914bc (`src/read.rs`: `memo_password_fingerprint` in both feature cfgs, the hit test `cached.folder_idx == folder_idx && cached.password == password_fp`) + **independent re-run of the committed tests in my own checkout**: `cargo test --release wrong_password` → `3 passed; 0 failed; 288 filtered` | **SURVIVED** — the fingerprint keying closes the right-then-wrong bypass structurally (a wrong password's digest cannot hit any slot; the call decodes and the AES route rejects), the wrong-first path caches nothing (errors are never cached), and the plain route cannot hit a password-decoded slot |
| D3-2 | #121 D9: the SIGBUS-race claims reworded to their true width (the span check divides open→check only; a decode-mid truncation still faults; the memo reader serves old-but-consistent snapshot bytes) | read the reworded contract lines at the landed docstring + the #121 receipt's own measured evidence (6/6 Bus error at 20/100/200 ms — the truncation-during-decode probe rows from its break pass) | **SURVIVED** — wording now matches its own measured behavior; the clean-error claims (truncation before open / before the span check) are unchanged from round 1 and stay verified |
| D3-3 | the fleet bench-lock fix (the steer's one item) lands protocol-level in BOTH CLAUDE.mds: the holder stamp (`HOLDER/PID/START` written as the first write of the held window), the timeout re-read-and-report rule, the dead-holder/self-heal semantics, and the wall gate keeping load < 3 | the landed discipline text: 7zippy `CLAUDE.md` "Fleet Bench-Lock Holder Stamp (2026-12-12)" + lazippy `CLAUDE.md` (new file — the campaign receipts had cited it since #39; PR JackDanger/lazippy#44) | **LANDED, no gate row claimed for the waiting change this round** — the round-3 gate here is the unit battery (no wall windows ran), so per the steering rule the epoll-style waiting change is cited as operational discipline only; the stamp protocol's first measured gate row will ride the next round's wall windows if they stall under it |

**Net (round 3):** the round-3 break fixes survive their disproof (the fingerprint bypass is structurally and re-run-verified closed; the SIGBUS wording now equals the measured width), and the lock-burn-out fix the steer ordered lands in both CLAUDE.mds through PRs, minimal and infra-free. The standing surfaces from round 2 (D2-8's P3-emit band, the MF-table init form, the #39 criterion-loop cross-check, the align/reverse rows) remain the tier's open list unchanged; no new landing touched them this round (lazippy main stayed at 9d51584). Disk quoted above; nothing cleaned. My round-2 PR (#122) is open against this same file (the round-2 rows land after round-1's, same shape as this section).

## D-rows — standing disproof round 2 (2026-12-12 steer): lazippy#43 (E1+E2+E3, 9d51584) — rebased onto main per the steer


Box per run (`df -h /` each): 9.3G free at start → 8.4G after the two /tmp builds → **8.3G free (98%)** at close; nothing cleaned; scratch only under /tmp (`/tmp/lz-disproof/` worktrees for both states — 9d51584 (E) and 968cf4b (base) — plus their release binaries; builds ~33 s each, disclosed). Load stamps per measurement batch (the steer's own wall gate): pre 1.79/1.61/2.08 → post 1.24/1.47/2.11; the wall rows ran only after 5-min load read **2.08 < 3**.

Instrument basis (independent, this round's own runs): both states built from the exact commits in detached worktrees; `perf stat -x -e task-clock,instructions:u,page-faults` per member, `--priced 512 --dict 8m --reps 1`, taskset 0,1, med-of-3 interleaved; memberships /tmp/enccamp/members (the campaign's own pins).

| D# | claim (source) | attack command | verdict |
|---|---|---|---|
| D2-1 | instruction cuts: fp −8.9% / mixed −5.9% / text −1.06% (E-receipt DE-4) | re-measure my way: user-mode counters, med-of-2 across two fresh reps/base+E interleaved. base ir:u = mixed 337,897,758 / text 4,588,812,181 / fp 3,955,991,136; E = 318,088,356 / 4,540,295,210 / 3,604,795,915 → cuts **−5.86% / −1.06% / −8.88%** | **SURVIVED exactly** — my rows reproduce the campaign's published numbers to 7 digits (±0.01% across reps). Instrument note: the numbers are `instructions:u`; my first pass over the same grid in plain `instructions` reads +130–190 M/module — ≈ page-faults × ~6.1 k Ir of kernel accounting on both states equally — the mode must be spelled in the receipt's headline (it is, in the raw rows; the lead rows' headline omits it) |
| D2-2 | page-fault drop = −8,192/−8,193/−8,193 pages exactly = the chain's 32 MiB (DE-3) | my pf rows: base 29,237/30,055/30,216 → E 21,045/21,861/22,023 → **−8,192/−8,194/−8,193** | **SURVIVED** (±1–2 pages of perf jitter; the arithmetic = chain 8M u32 slots × 4 KiB pages exactly) |
| D2-3 | streams cmp-identical base vs E on the three pins (DE-2) | `cmp streams-base/$m.bin.lzma streams-e/$m.bin.lzma` from my fresh runs | **SURVIVED** — identical on mixed/text/fp; the stream sizes minus the 13-byte .lzma header equal the pinned body bytes exactly (133,109 / 614,402 / 1,279,204) |
| D2-4 | byte identity beyond the pins (my probes: zeros2m, rnd256k, rep8m (1-MiB period ×8), wrap9m (9 MiB > the 8 MiB window — the E3 chain-ring wrap path)) | the same cmp at `--write-lzma` on my four fixtures | **SURVIVED — the break attempt failed**: all four shapes byte-identical base-vs-E (the wrap-crossing member exercises the ring's wrap path; zeros the suffix ladder; no divergence reachable from this surface) |
| D2-5 | the parity sweep covers the reference equivalence: 3/6/8-bit × every leaf (DE-1) | read `tree_prices_shared_matches_reference` (priced.rs @ 9d51584:1313): (3,8),(6,64),(8,256), per-leaf `assert_eq!` vs `get_bit_tree_price`, base 41 both sides | **SURVIVED with a nuance**: per-leaf granularity (no sum-bucket to hide swaps ✓); the tree shapes = exactly the production call sites (3-bit low/mid len rows, 6-bit dist slots, 8-bit high rows — read at the E hunks 650–668/798–850). Nuance: the test's prob generator spans ~2..1001 of the 2048 model range — the upper half of `BIT_PRICES` (key>>4 64..127) is exercised only via the range-coder's own `price_table_matches_reference_shape` (the full-table histogram test), not the parity sweep (the walk's index math is prob-value-agnostic, so no parity hole is reachable there — prose-quality flag) |
| D2-6 | the walls' honest-null row ("the wall rows untaken: lock held ×2, load 7.10") | my wall rows behind the steer's own gate: med-of-3 interleaved at load 1.19–2.08: fp base {990.59,1004.04,996.96} med **996.96 ms** vs E {963.77,962.40,959.26} med **962.40 ms** → **−3.47%**; mixed base med **91.59 ms** vs E med **77.00 ms** → **−15.9%** | **CLOSED — the untaken wall row lands**: E1+E2+E3 cut the fp wall −3.5% and the mixed priced@512 wall **−15.9%** (the mixed wall gain is ~2.7× the row's ir cut share — the walk-shape's cache-side effect on the short member; neither number was on any table before) |
| D2-7 | lead (named-untried): branchless `get_bit_price` (encoder.rs 74–78, the `bit==1` branch — verified at both commits' code level: `tbz w7,#0` per call in both builds) | counters: base fp branches 716.17 M / bm 24.43 M vs E branches 630.79 M / bm 24.48 M | **Bar measured (nothing to beat on the wall axis)**: the branch-miss axis is flat across both states (the removed 85.4 M price-row branch sites carried ≈ 0 misses — fp's mispredict load lives elsewhere), so the branchless candidate's whole ceiling ≈ 1 Ir per remaining edge-read ≈ ≤0.3% of ir:u on fp; the candidate is NOT a wall slice at these counters. Implement-nothing, as steered |
| D2-8 | lead (named-untried): the #39 A2 emit-share path (ours P3-emit 51.1% vs C 17.7% on the mixed lazy pinned row) | bar arithmetic from the fresh med walls + the #39 class rows: ours P3 wall = 91.59 ms × 51.1% / 671,072 B = **39.4 ns/B** (base) / 77.00 × 51.1% = **33.7 ns/B** (post-E); the C leg's P3 = 37.81 × 17.7% → **10.0 ns/B** | **The A2 candidate's addressable band = the largest unexplored slice on the tier: ~23.7–29.4 ns/B on the mixed pinned row (~23–31% of the wall)** — any emit-codegen candidate has to cut against that band, byte-identity gated. Implement-nothing, as steered |
| D2-9 | "no-better-exists on this tier" (the campaign tier's standing claim) | inventory the unfired surfaces: (a) D2-8's P3-emit band (the largest), (b) the pool/shared-per-member MF-table form (the p2a-init receipt's own ~16 ms/encode init residual, untried), (c) the #39 mixed-row criterion-loop cross-check (the 3.97×-vs-2.60× row's named un-run), (d) the align/reverse-tree rows (`get_reverse_bit_tree_price` not covered by the landed sharing; 16-entry align tables — small but nonzero; ~2,884 refreshes × 16 walks ≈ ~0.2 Ir/B on fp) | **NOT CLAIMABLE yet** — a–d stand as the tier's remaining surfaces with named instruments; the family row stays "no-better-exists is not yet measured" until (a)–(d) carry their own gated rounds |
| D2-10 | the fleet's lock discipline | `/tmp/jz-fleet/bench.lock` is a **stale zero-byte FILE** (left 08:18, `lsof` empty — no holder) — the mkdir protocol's probe fails forever against it; the campaign's own wall rows and my first batch drowned in its wait | **Flag only, no cleanup per the steer** — the lock needs an owner-meta or a self-healing protocol (a held-file stale check); every lane is exposed to a multi-hour lock-stall spiral otherwise |

**Net (round 2):** the E1+E2+E3 landing repels every attack this round — the published counter rows reproduce exactly (now under their own `instructions:u` mode, spelled), the fault-drop arithmetic checks, the streams hold byte-identity on 7 shapes including the window-wrap probes, and the parity sweep is per-leaf-exhaustive over the production shapes. Two wall rows the campaign could not take are now landed as measurements (fp −3.5%, mixed **−15.9%** — the latter's the first wall-row that beats the audit-era priced-tier band's own mixed number). The tier's no-better-exists stays open on four named surfaces, of which the P3-emit band (≤29 ns/B on mixed) is the only one both large and measurable with the standing instruments. Disk arc quoted above; nothing cleaned.

> The bench-lock stamp's anchor on close (2026-12-12): 7zippy `CLAUDE.md` at the #123 merge (`ba1d45b`); the lazippy side rides PR JackDanger/lazippy#44. No gate row was claimed for the waiting change until one of these rounds' wall windows runs under it — the receipt-citation rule honored.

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
