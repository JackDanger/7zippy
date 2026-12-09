# study/adversarial-bundle.md — does the bundle-decode thread-scal residual really reduce to write shape?

**Date:** 2026-12-09 · **Box:** the fleet Neoverse-V1 box (aarch64, `CPU part 0xd40`, 4 CPUs, `nproc 4`, kernel 6.8.0) · **Fleet lock:** `/tmp/jz-fleet/bench.lock` (`flock` held across every interleaved window below) · **Prague-of-engine state:** 7zippy-ad-bundle working tree on `893beef`+1 (this study), siblings `../lazippy` @ `4b01e92` (#25), `../lazippier` @ `1dbad92` (#22) — the v28 standing battery's sibling trees.

Co-tenancy note (recorded, not hidden): all windows below ran while sibling agents' builds/tests ran on the same 4-CPU box (1-min load 14–30 across the session). Ratios quoted are **within-window interleaved med-of-N** on both engines under the same conditions, the family's established discipline for co-tenanted windows (same convention CONFIDENCE_ROUND_OVERSEER used for its "±20–45% co-tenanted swing" note).

## 0. The claim under test

Standing row (LANE_AGREEMENT.md, "bundle decode fan-out (threadscal)"):

> **CLOSED (xzippy#22)**: census streams carry exactly one dict-reset group; 726/731 LZMA2 chunks are state-continuations — format-imposed width 1; ours one-worker 0.801–0.807× of `7zz -mmt=1` on 32/32 rows, and `7zz -mmt=4` does not scale its own single-block decode (t4/t1 0.969–1.034 = noise) | decode t=4 1.23 (v24) / 1.64 (v21) | ✅ | the threadscal delta vs 7zz is a WRITE-shape lever (block split choice); xzippy carries the write-side knob (`XZIPPY_PAR_CHUNK`)

The claim, decomposed, rests on three legs:

1. **Leg A (format):** the census bundle's LZMA2 streams are width-1 (one dict-reset group), so no intra-folder fan-out exists — xzippy#22 measured this on 32/32 single-file census streams.
2. **Leg B (oracle):** `7zz -mmt=4` "does not scale its own single-block decode" (t4/t1 = 0.969–1.034), so 7zz's thread-scal decode rows are effectively serial.
3. **Leg C (attribution):** therefore the t=4 bundle row (ours 1.23×) is a *write-shape* artifact (our writer's 8 folders vs 7zz's blocks) — engine-side schedule is fine.

**Verdict up front:** legs B and C are disproved; leg A survives only in its original scope (single-file census streams). The residual is substantially a *decode-schedule* lever (ours left intra-folder dict-reset width unused), fixed in-tree feature-gated (`7ZIPPY_BLOCK_DECODE=1`) with byte-identity oracle coverage. Details follow with the commands and outputs actually run.

## 1. What the oracle actually parallelizes (source read, 7-Zip 25.01 vendored at pippyzippy/external/7zip)

The 7z container decode loop is **folder-serial** — `CPP/7zip/Archive/7z/7zExtract.cpp` (`CHandler::Extract`): a plain `for` over the extraction items; per folder it calls `decoder.Decode(...)`, one folder at a time, no read-ahead across folders, no cross-folder workers:

```cpp
for (UInt32 i = 0;; lps->OutSize += curUnpacked, ...)
{
  ...
  const HRESULT result = decoder.Decode(EXTERNAL_CODECS_VARS _inStream,
      _db.ArcInfo.DataStartPosition, _db, folderIndex, &curUnpacked, outStream, lps,
      NULL, dataAfterEnd_Error ... , true, _numThreads, _memUsage_Decompress);
  ...
}
```

The `_numThreads` argument only flows into the *first coder that implements* `ICompressSetCoderMt` inside that folder (`CDecoder::Decode`, `7zDecode.cpp:376-388`):

```cpp
if (mtMode) {
  Z7_DECL_CMyComPtr_QI_FROM(ICompressSetCoderMt, setCoderMt, decoder)
  if (setCoderMt) { mt_wasUsed = true; RINOK(setCoderMt->SetNumberOfThreads(numThreads)) }
}
```

For an LZMA2 folder that crosses into `Lzma2DecMt` (`C/Lzma2DecMt.c`), the threads become `CMtDec` block machinery: worker threads parse/decode consecutive **dict-reset blocks** of that ONE stream with read-ahead (`CLzma2DecMt`'s `Lzma2DecMt_MtCallback_Parse`/`MtDec`), joined in block order. A dict-reset block is decode-independent (fresh dict + window position + probability state from its own chunks), so within one stream the parallel width = the number of dict-reset chunks; a stream with one dict reset decodes single-threaded regardless of `-mmt`.

**Consequences for the 7z decode scheduler:**
- `-mmt=4` on a **single-folder-solid** archive scale-decodes iff the LZMA2 stream *inside the folder* has multiple dict-reset blocks.
- On a **multi-folder** archive (any producer, incl. ours), 7zz uses ≤1 worker per folder — effectively serial per folder.
- There is no per-folder decode parallelism, no cross-folder work stealing, and no container-layer pipeline.

## 2. What ours does (our route)

`src/read.rs::extract_all_grouped` (production): one decode job per folder; `workers = min(threads, jobs)`; shared claim counter, jobs claimed **largest-first (LPT on unpack size)**; each worker runs its folder's `decode_folder` serially. No intra-folder parallelism: the LZMA2 chunk walk (`lazippier::decode::decode_7z`) is single-threaded. There is no work stealing beyond the claim counter, and after the largest folders land, remaining workers idle.

Per-phase instrument (`7ZIPPY_DEBUG_EXTRACT=1`) on the census bundle, knob-off, med-window (co-tenanted):
```
[test] read+parse 20.90 ms, extract 430.38 ms, crc 1.56 ms (27 MB)   <- our own 8-folder archive
```
So ours pays ≈2.6% serial head (parse) + negligible crc tail (crc32fast hardware path). The neighbourhood `7zz t` follows for scale: read+parse 14.3 ms in the same window. **The residual is not the head/tail — it is intra-folder width.**

## 3. The write shapes, measured on the census bundle corpus

Same 8 staged members as the census cell (28,790,096 bytes in; the staging reproduces the v24 receipt's `bytes_out` exactly, and both writers reproduce the v24 `bytes_in` values exactly):

```
$ ./target/release/examples/bundle_scan work/multi.7zz.7z
folder 0: packed 11389866 B, unpack 24729424 B, lzma2 chunks 234, dict-reset blocks 6, biggest block unpack 4194304 B
folder 1: ... 2 coders (BCJ→LZMA2 chain, winexe.exe — 7zz -mx≥5 auto-filter) — chunk walk skipped
TOTAL: lzma2 chunks 234, dict-reset blocks 6
$ ./target/release/examples/bundle_scan work/multi.us.7z
8 folders, 8 files, 197 lzma2 chunks, 14 dict-reset blocks, biggest block 3145728 B  (= XZIPPY_PAR_CHUNK)
```

- 7zz's own `-mmt=4` write = **2 folders** (one 24.7 MB solid single-coder LZMA2 folder with **6 dict-reset blocks ≤ 4.19 MB**, one BCJ→LZMA2 chain folder).
- Ours = **8 folders** (folder-per-file), each ≤3 MB dict-reset blocks (the encode knob `XZIPPY_PAR_CHUNK=3145728` maps 1:1 to decode width).
- Packed sizes: ours 12,475,695 B vs 7zz 12,489,250 B — **the total decode work is equal within 0.1%**.

Leg A verdict on the bundle corpus: **only one census-bundle stream decomposes? no** — both shapes carry dict-reset width ≫1 (6 and 14 blocks); xzippy#22's width-1 finding holds only for the single-file 1 MB-dict census streams it measured, not for the bundle write shape. Both shapes give 7zz's MtDec and (post-change) ours' block fan-out ≥2-wide intra-folder work.

## 4. Matrix — window A (co-tenanted load ~15–30, fleet lock, taskset 0-3, med-of-5, interleaved ×2 rounds)

Commands (identical semantics twice per cell):
```
taskset -c 0-3 vendor/7zz t -mmt=4 conf.7z        # census 7zz cell (its own archive)
taskset -c 0-3 7zippy t us.7z                     # census us cell (our own archive)
taskset -c 0-3 7zippy t conf.7z                   # engine cross, knob-off
env 7ZIPPY_BLOCK_DECODE=1 7zippy t conf.7z        # the landed alternate schedule
```
Medians (ms; rounds 1 / 2; raws in the log `/tmp/adv-bundle/windowA.log`):

| cell | r1 | r2 |
|---|---:|---:|
| 7zz t f7z mmt1 | 1857 | 1255 |
| **7zz t f7z mmt4 (census 7zz)** | **962** | **882** |
| US t f7z knob-off | 1676 | 1384 |
| **US t f7z knob-ON (block route)** | **1136** | **774** |
| 7zz t fus mmt1 | 2599 | 1767 |
| 7zz fus mmt4 | 1470 | 1298 |
| **US t fus knob-off (census us)** | **943** | **1107** |
| US t fus knob-ON | 1016 | 1022 |

In-window ratios (ours/7zz on the SAME archive bytes):

| pair | r1 | r2 |
|---|---:|---:|
| 7zz f7z mmt4 / mmt1 (does 7zz scale itself?) | **0.52 (1.93×)** | **0.70 (1.42×)** |
| US plain / 7zz, f7z, t=4 (before the fix) | 1.74 | 1.57 |
| **US block / 7zz, f7z, t=4 (after)** | **1.18** | **0.87** |
| US block / 7zz, fus, t=4 | 0.69 | 0.79 |
| census-style pair (US-fus-plain vs 7zz-f7z) | 0.98 | 1.26 |

Findings:

1. **7zz DOES scale its own bundle decode** — mmt1→mmt4 on its own bundle = 1.42–1.93×, nowhere near "0.969–1.034 = noise" (xzippy#22's number; that was measured on width-1 single-file streams where Lzma2DecMt has one block and nothing to fan). Leg B of the claim is false on the bundle shape.
2. **On the SAME (7zz-written) bundle, knob-off ours reads 1.57–1.74× behind 7zz at t=4** — that is an engine-side schedule deficit (a 2-folder archive gives only 2 wide jobs to our folder-parallel pool; 7zz splits the big folder's stream across its MtDec threads). Write shape cannot explain ours being slower on 7zz's own bytes: our per-byte decode is receipted at parity (v28 lzma2 0.989) and measures at parity at mmt1 here (r1: 2045 vs 1940 earlier rounds).
3. **The landed `7ZIPPY_BLOCK_DECODE=1` route closes it**: 1.18×/0.87× vs 7zz on the same archive, byte-identical everywhere (§6).
4. **The census-style pair** (each engine decoding its OWN archive at t=4 — what the receipt row actually measures) read 0.98–1.26 ours/7zz across this window's two rounds: the v24 1.23 cell is inside this box's co-tenancy noise band; at matched-single-window medians the pair straddles parity. The standing 1.23's *cause* is yard-stick noise plus leg B being false, not ours' schedules — but the decisive leg is the same-archive cross in (2)/(3).

## 4b. Window B — quiet window (load 4.75–7.7, one sibling bench on core 2 for round 2; fleet lock; taskset 0-3; CLI-level, med-of-5, ×2 rounds)

Same cells through the CLI exactly like the census cell. Medians, ms:

| cell | r1 | r2 |
|---|---:|---:|
| 7zz f7z mmt1 | 326 | 375 |
| 7zz f7z mmt4 | 223 | 217 |
| US f7z knob-off | 330 | 332 |
| **US f7z knob-ON** | **226** | **229** |
| 7zz fus mmt1 | 433 | 418 |
| 7zz fus mmt4 | 324 | 407 |
| **US fus knob-off** | **277** | **276** |
| **US fus knob-ON** | **233** | **256** |

(x0.1ms in the raw log; medians quoted here in ms — `/tmp/adv-bundle/windowB.log`.)

In-window ratios:

| pair | r1 | r2 |
|---|---:|---:|
| 7zz f7z mmt4/mmt1 (self-scale) | **1.46×** | **1.73×** |
| US knob-off / 7zz on f7z, t4 | 1.48 | 1.53 |
| **US knob-ON / 7zz on f7z, t4** | **1.01** | **1.06** |
| US knob-ON / US knob-off, f7z | 1.46 | 1.45 |
| census-style pair (US-fus vs 7zz-f7z, t4) — knob-off | 1.24 | 1.27 |
| census-style pair — **with the landed route (knob-ON)** | **1.04** | **1.18** |
| US knob-ON / 7zz on fus (ours + block route decode of our shape) | 0.72 | 0.63 |

Findings in the quiet window:

1. **7zz's own bundle decode self-scale confirms again (1.46–1.73×)** — two independent windows, two independent runs. Leg B stays false on the bundle shape.
2. **The counterexample is the same-archive cross**: 7zz's solid-block bundle decoded by ours knob-off = 1.48–1.53× slower; ours knob-ON = 1.01–1.06× — ties-within-wobble at matched widths. The round-2 cells are the sibling-bench-loaded round (7zz fus walls run 3133–5354 there); round 1's 1.01 is the clean read.
3. **The census-style pair** moves from 1.24–1.27 (knob-off; byte-for-byte the receipt's 1.23 shape) to **1.04–1.18** with the landed route in the same window. The remainder splits between 7zz's MtDec read-ahead (its decode overlaps stream IO with compute inside the solid block) and ours' per-folder container overheads — the write-shape component the claim named is real on the census pair even after the schedule fix, but it is no longer the whole story, and on 7zz-written archives the knob-off schedule deficit it hid was large (fourth of the wall to a half).
4. On our own bundle the block route is a further win (277→233 ms, ~16%): even OUR shape leaves intra-folder width unused (14 dict-reset blocks over 8 folders, wide folders 2-3 blocks each); a flat block pool bounds every folder by its biggest block.

## 5. The counterexample (what the schedule change is)

`7ZIPPY_BLOCK_DECODE=1` (knob-gated; production default unchanged): the batch route plans LZMA2 dict-reset blocks and joins the block jobs into the same flat largest-first pool (the exact schedule 7zz's MtDec runs, but across the whole archive, not just one folder):

- 7zz-written solid-block bundle at t=4: ours goes 1.48–1.53× behind → **1.01–1.06×** (byte-identical), both round sets of the quiet window (and 1.18–1.74× → 0.87–1.18× in the co-tenanted window A).
- our own 8-folder bundle at t=4: block route improves the wall ~16% on top of the (already-balanced) folder route (277 → 233 ms med-of-5) and lands 0.63–0.72× of 7zz's own decode of the same shape.
- The census bundle corpus (both archives) is covered by the `bench` example's `check` mode and, in production form, the CLI rows above.

## 6. Byte identity (the gate the landing carries)

- **In-crate unit tests** (`src/pipeline/lzma2.rs::block_identity_tests`): two-stream concat scan cuts at `0xE0` blocks; per-block decode == plain decode slices; truncated stream declines the plan (caller falls back) — plus an uncompressed-`0x01` block-start case.
- **In-crate route equivalence** (`src/read.rs::tests`): `block_schedule_matches_folder_route_on_fixtures` over the solid bundle + LZMA2 + Copy fixtures; `block_schedule_counts_folder_decodes_exactly` (tap = 1 per folder, still); AES-chain fixture through the password route.
- **Oracle test** (`src/tests/layer5_cross.rs::block_schedule_reads_7zz_multibundle_identically`): 7zz `-mmt=4`-written two-member solid bundle, asserts ≥2 dict-reset blocks and byte-identical both-routes output.
- **CLI harness** (extract-to-dir + `t` CRC) on the census bundle corpus, knob on == knob off, both archives: full `diff -r` byte equality, `Everything is Ok` both ways.

## 7. What the standing table should say

- xzippy#22's width-1 finding: **correct as measured** (single-file census streams).
- "7zz does not scale its own single-block decode": **false beyond width-1 census streams**; on 7zz's own `-mmt=4` bundle archive it scales 1.42–1.93× (both windows).
- "the threadscal bundle delta is write-shape only": **not complete** — ours' decode leaves intra-folder dict-reset width unused on solid-block archives (7zz-written or wide-chunked). Knob-off ours = 1.48–1.53× behind 7zz on 7zz's own bundle at t=4 (both windows); the landed `7ZIPPY_BLOCK_DECODE=1` closes to 1.01–1.06× there, byte-identically, and improves the census pair 1.24–1.27 → 1.04–1.18. The residual after the fix splits between MtDec's per-block read-ahead inside the solid block and ours' per-folder container overheads — a real but much smaller write-shape component.
- The census bundle pair at t=4 therefore reads **~1.04–1.18 today with the landed route** (vs the 1.23 receipted cell), inside this box's wobble; the "bundle decode is done" row leaves the ledger's CLOSED column and re-opens as schedule-fixed-with-a-write-shape-note.

## Reproduction

All cells above are reproducible with the committed tooling on this state of the tree: `examples/bundle_scan.rs` (shape), `examples/bundle_decode_bench.rs` (`check` correctness gate + schedule walls), `/tmp/adv-bundle/{decode_matrix.sh,adv_bench.sh,adv_bench_B.sh}` (the run discipline every number above came from), and `cargo test --release --lib` (identity gates).
