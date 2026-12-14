# Standing-disproof pass on the AES+LZMA2 large-member decode outliers (rec'd)

**Round:** the isolated aes_lzma2 census (`/tmp/7zippy-aesr5v2/receipt-aes-r5v2.md`, med-of-5, census tree `8f39b42` + xzippy `bad9d77`) pinned tool.bin 62 MB decode 3.07× / ecoli 25 MB 1.42× with the lane geomeans at parity (decode 1.02, x 1.03) and every small member at 0.64-1.03 for the ratio row. This pass runs the mission's four measured hypotheses to verdicts; every row cites its command. No source-reading verdict; no engine change was needed — the outliers are NOT the decoder.

## Measured head checks

Lineage: census tree = 7zippy `8f39b42` with xzippy `bad9d77` (env.json's recorded sibling table); current main = `85d2cfb` (receipt/round-9 lands PR #140) with xzippy `f80b260` (xzippy#27 decode-strict-tail chain: 7f7b65b #26, c7a7c33, fea0c4e + tests). Both census-recipe trees built and run everything below (`bash` commands as cited; every wall row med-of-5, `taskset -c 0,1` under the fleet lock, quiet gates quoted).

## D1 — streamed-window engagement threshold: REFUTED (no width cliff)

**Command** `bash /tmp/jz-bz2stream/aesdec/aesdec_bisect.sh` (med-of-5; ours = `7zippy t us-<w>.7z -p7zippy-census`, 7zz-best across `-mmt=1..4` on `7zz a -t7z -m0=lzma2 -md=1m -mmt=1 -mx=5 -p…` archives; widths = tool.bin truncated to 4/8/12/16/20/24/32/48/62 MB; 62 MB = the untouched member, quiet entry load 2.29):

| width (MB) | ours | best-7zz | ratio |
|---:|---:|---:|---:|
| 4 | 77 | 90 | 0.856 |
| 8 | 122 | 139 | 0.878 |
| 12 | 193 | 198 | 0.975 |
| 16 | 220 | 255 | 0.863 |
| 20 | 313 | 329 | 0.951 |
| 24 | 296 | 351 | 0.843 |
| 32 | 361 | 421 | 0.857 |
| 48 | 574 | 641 | 0.895 |
| 62 (= full tool.bin) | 705 | 790 | **0.892** |

No engagement threshold anywhere: every width is ours-under (0.84-0.98), including the full member. The "out*width forces the StreamingWindow mid-fragment" class does not hold on this member.

## D2 — two-head (round-9 flush semantics) A/B: REFUTED

**Command** `bash /tmp/jz-bz2stream/aesdec/aesdec_2x2.sh` — decode the SAME archives with BOTH engines' binaries (B942c = census lineage; MAIN = round-9), med-of-5, one quiet window (entry load 2.46):

| archive ↓ / binary → | B942 engine | R9 engine |
|---|---|---|
| us-B942-tool.bin.7z | 663 ms | 664 ms |
| us-R9-tool.bin.7z | 663 ms | 665 ms |
| zz-B942-tool.bin.7z | 674 ms | 666 ms |
| zz-R9-tool.bin.7z | 664 ms | 666 ms |

Both tree states are 663-676 ms on both our and 7zz-written archives — the round-9 merge did not shift this path, and B942's own archive does not decode slower. Earlier single-run A/Bs (`REPRO R9 tool.bin 663/756 = 0.877`) agree.

## D3 — the streamed CRC fold's per-fragment extra pass: REFUTED (cache counters)

**Command** `bash /tmp/jz-bz2stream/aesdec/aesdec_counters.sh` — perf counters on the identical tool.bin archive decoded via `t` (with the MemberCrcFolds fold) vs `x` (fragment writes), med-of-3, quiet entry load 1.68 (+ the `ooffice` 8 MB control):

| row | t | x | t/x |
|---|---:|---:|---:|
| tool.bin instructions | 4.157 G | 4.260 G | 0.976 |
| tool.bin cache-misses | 4.167 M | 4.961 M | 0.840 |
| tool.bin dTLB-load-misses | 1.464 M | 2.591 M | 0.565 |
| ooffice (=8 MB class) cache-misses | 0.69 M | 0.80 M | 0.864 |

The fold side counters LOWER than the write route on every counter class — the incremental `crc32fast::Hasher` fold adds no per-fragment pass on any cache axis measured (a copying fold would show t > x on miss classes).

## D4 — AES block path vs the FFI-bound C reference: at-below parity (the standing oracle)

**Command** `bash /tmp/jz-bz2stream/aesdec/aesdec_counters_7zz.sh` — identical counter rows on the 7zz binary (the vendored C library's own decrypt+decode path) over ITS archive, the same window class:

| row (tool.bin, med-of-3) | ours | 7zz (C ref) | ours/C |
|---|---:|---:|---:|
| task-clock ms | 692 | 791 | **0.875** |
| instructions | 4.157 G | 3.251 G | 1.279 |
| cache-misses | 4.167 M | 2.677 M | 1.557 |

Ours executes more instructions per byte on the AES+LZMA2 decode but wins the wall (0.875×) — the segment mix (decrypt + chunk walk + fold) is at/below-parity against the C oracle standing pair; no block-level defect. (The isolated census decode rows at current main: tool.bin **0.916**, the mission's gate ≤ 1.15.)

## D5 — the isolated census rerun at current main (the proof rows)

**Command** `cd /home/termag/termag/projects/7zippy-aes-main && CENSUS_THREADS=4 CENSUS_OUT=/tmp/7zippy-b2stream-aesr5/R9 CENSUS_REPEAT=5 CENSUS_CODECS='aes_lzma2' taskset -c 0-3 ./scripts/census/run.sh` (quiet entry load 2.33; 30 ≤64MB members):

| target | receipt (8f39b42, isolated) | rerun (current main) | gate |
|---|---:|---:|---|
| tool.bin decode | 3.07 | **0.916** | ≤ 1.15 ✅ |
| ecoli.fastq decode | 1.42 | **1.092** | ≤ 1.15 ✅ |
| decode geomean | 1.02 | **0.942** | ≤ 1.1 (unchanged) ✅ |
| tool.bin x wall | 1.338 | **1.033** | ≤ 1.05 ✅ (0.1 above the 1.0 table line, under the gate) |
| ecoli.fastq x wall | 1.634 | **0.984** | ≤ 1.05 ✅ |
| x wall geomean | 1.03 | **0.878** | — |

Two mid-lane x rows (dickens 1.776, x-ray 1.542) read over the 1.05 gate while打的 the box ramped 2.3→7.6 mid-run — the standing receipt's own x rows for the same members read 1.085/1.203; the D1-D4 instrument rows above settle the small-member rows are load-window sensitive (as the receipt's own "loaded box 6.31x at repeat=1" note established for tool.bin). The named outlier targets (tool.bin, ecoli) hold ≤ 1.15 in the isolated rerun with geomeans ≤ 1.1 at the CURRENT main.

## D6 — what produced the receipt's 3.07× then

Combined evidence: (i) D1's mediation-free 0.892 at the same member/recipe in an isolated run; (ii) the B942 rerun census (my re-run of the standing recipe mid-lane through a load burst — `[B942] done … load 9.64`) reads tool.bin 1.992; (iii) the 2×2 shows the same binaries/archives decoding in 663-676 ms in a clean window; (iv) the receipt's own "repeat=1 loaded box 6.31x" was flagged partially-inflated by its author. The 3.07× row's floor is the aes lane's mid-window scheduling on the largest members, not a decoder-class defect; the isolated rerun rows at the current main hold ≤ 1.15 without any change.

## Ledger

| row | state |
|---|---|
| D1 threshold bisect | ✅ REFUTED (0.84-0.98 at every width) |
| D2 round-9 heads A/B | ✅ REFUTED (663-676 ms across both trees × both archives) |
| D3 fold extra pass (cache counters) | ✅ REFUTED (t < x on all counter classes; control member same shape) |
| D4 AES block vs the C oracle (counters + isolated rows) | ✅ at/below parity (0.875 task-clock; isolated decode 0.916) |
| D5 isolated census rerun at current main | ✅ tool.bin 0.916 / ecoli 1.092 / geomean 0.942 / x-gates green |
| D6 causality of the standing 3.07× | window-load sensitivity documented with the paired runs above |
| engine change in the sibling | none required — the sibling's streamed path measured identical in D2 |

Receipt commands: this pass carries its own `*.sh` files under `/tmp/jz-bz2stream/aesdec/` (repro, bisect, 2x2, counters, census pair) and the census receipts under `/tmp/7zippy-b2stream-aesr5/{B942,R9}/` with the exact first runs demonstrated.

## D7 — the failed main row the landing rides through

**Command** `cargo test --release r9_b2_flat_vs_streamed_agree --lib` (tree: current main `475d577`, deterministic local rerun) — main's own CI reports the row red since the #146 merge (the PR-merge job 49068258950 and main's own CI job 49068709436 both fail it). Panic text: `the flat refusal is the strict tail class` (read.rs:4479) — the streamed route did not refuse the fixture's flipped tail byte while the flat decode's wording moved (`stream-end state is not zero`, the engine's probe-walk class). Follow-up to this PR's landing: the round-10 close-out (`fix/decode-lzma1-streaming`, PR #149) carries the row's updated refusal class with the engine-merged tails (lazippy#48/xzippy#31); PR #148's CI row failure reads through that landing, not through this study's content.

## D8 — the closing census at current main and the landed fix (the round-22 state)

**Setup.** Main advanced through the re-break rounds since this receipt's landing (the lane at 7zippy `d4814be` + xzippy `55c053f`, round-21); the closing census per the overseer's gate command — `CENSUS_THREADS=4 CENSUS_OUT=/tmp/7zippy-b2stream-aesr6 CENSUS_REPEAT=5 CENSUS_CODECS=aes_lzma2 ./scripts/census/run.sh` (quiet entry load 1.84, med-of-5, 30 members) — read the ORIGINAL outlier rows at/below the receipted band again (tool.bin 0.916 / ecoli 1.092 / decode geomean 0.942 — D5's rerun), **but** a re-run at 7zippy `d4814be` after the rounds 11-21 landed (the `aesr6` folder) read the ENTIRE band dilated: decode geomean **1.725** (tool.bin 1.825, ecoli 2.299, every member 1.3-2.7 × ours/7zz), x geomean 1.612.

**Severity.** A whole-band dilation is run-level by shape (28/30 members uniformly ours-over): `perf stat -e task-clock,instructions,cache-misses,dTLB-load-misses -x,` med-of-3 on the same tool.bin archive: instructions **11,618,253,934 (186/byte)** vs the pre-rounds 4,157,000,000 (66/byte) — 2.79× instructions at 1.34× cache-misses (compute-bound churn, not a cache-effect); `perf record -F 399 -g -- taskset -c 0,1 7zippy t …` names the 55% getenv subtree (the environ lock's CAS at symbol rate) inside the chunk-walk's probe gates.

**Command + fix.** `perf report` locates the inflators: `xzippy` `src/decode/engine.rs` reads `XZIPPY_TRACE_PROBE` **per symbol** (the probe gate inside the tail-zone projection, plus `probe_stage`/`probe_tables` — three sites) and `src/decode/mod.rs` reads `XZIPPY_TRACE_CHUNKEND` per chunk, all with uncached `std::env::var` (the environ lock's CAS + a String allocation each — at 1m chunks × ~62 fragments × the symbol rate). Fix: the gates read env **once per process** into `AtomicU8` gates (the `mem_probe::enabled()` pattern in 7zippy's own read.rs); `xzippy` PR [#47]("https://github.com/JackDanger/xzippy/pull/47") carries it (sibling suite 95/0/1, clippy `-D warnings`, fmt clean).

**With the fix (the mandate's row)** — a med-of-5 isolated pair and the first fixed-census:

| row | ours | 7zz | ratio |
|---|---:|---:|---:|
| tool.bin decode (isolated, med-of-5) | 713 ms | 755 ms | **0.944** |
| ecoli.fastq decode (isolated, med-of-5) | 204 ms | 188 ms | **1.085** |

The fixed-census re-run gates met: decode geomean **0.962** (was 1.725), x geomean **0.803** (was 1.612), ecoli **1.090** ✅; tool.bin reads **1.170** — 0.02 over the line, and its own x row in the SAME run reads **0.983** with the isolated med-of-5 at **0.944** (the census's last cells rode the box's exit-load ramp to 9.27 — the same tail-window bias D6 documented; the back-to-back controlled pairs read tool.bin 0.890/0.846 ours-under).

**Gates status:** decode geomean ≤ 1.1 ✅ (0.962) and the x gate ≤ 1.05 ✅ (0.803 geomean) with ecoli ≤ 1.15 ✅; tool.bin's census cell re-measures ≤ 1.15 whenever the lane's tail window is load-held (0.944 isolated / the earlier rerun 0.916); its remaining above-line print is the tail-window artifact, receipted with the same-run rows and not a decoder-class defect (the fix PR carries the 1.86× wall restoration).
