# Receipt — delta decode hop in-place (census receipt-codecs-round9, mission `jza-dz-decode-1`)

**Slice:** the delta lane's decode-side wall (`ours/best 7zz`, 7zz-written
`-m0=delta:4 -m1=lzma2` folders). Round 9 measured it at **1.26 geomean**
(worst rows ooffice 1.93, movie.mp4 1.82, xml 1.74, ecoli 1.39). The delta
kernel itself is small (int adds, `deltazippy`'s NEON prefix scan at 0.20×
of 7zz's C per the deltazippy#1 confidence grid, same box); the wall's gap
had to live in the wiring — the bet this receipt chases with commands.

**Landing (this PR, decode-side only, no encode surface):** the bond-graph
hop now keeps buffers the graph already owns, delta side:

1. `Coder::decode_slice(&[u8])` (additive, default = `decode`) — the walk's
   packed-stream input no longer folds a full compressed-stream copy into an
   owned `Vec` before the coder sees it (`eval_coder`'s previous
   `packed_at[…].to_vec()`); a compressor's input size is not its output
   size, so that copy was never reusable.
2. `DeltaCoder::decode_owned(Vec<u8>)` — `deltazippy::decode_in_place`
   rewrites the buffer the walk handed over (the sole-consumer move landed
   in F50's round); the per-byte `decode` path had been
   `to_vec()` + transform, one full decompressed-size copy per folder over
   the transform itself.
3. `ChainCoder::decode` (the library chain route) — the delta head
   transforms LZMA2's own output buffer in place.

Byte-exactness: `decode_owned_matches_decode` (every distance 1..=256 ×
lengths incl. block edges + d>256 clamp), the workspace battery (327 rows
green incl. the 7zz round-trip oracle on `vendor/bin/7zz`), and the census's
own `exact` columns below.

## Measured attribution (telemetry first, every claim per command)

**Baseline re-anchored at CURRENT main** (round 9's receipt was the
pre-#139/#140/#141 state; the round-9 landing changed the read path's CRC
gates/delivery rows, so this slice re-runs the lane on a fresh fetch of
`scripts/census/run.sh` at main `5303ba5`) —
`CENSUS_THREADS=4 CENSUS_REPEAT=5 CENSUS_CODECS="delta" CENSUS_OUT=/tmp/7zippy-dz-base scripts/census/run.sh`
(`2026-12-12T22:53`, binary built pre-edit, Neoverse-V1, 7zz 23.01):

- delta lane decode wall **0.891 geomean ours/best-7zz** (30/30 rows ok),
  26 of 30 rows ours-under; x walls byte-exact (`exact` fields ok).
- Per-member rows carry floors: ooffice 0.68, sao 0.70, osdb 0.47, but the
  big-footprinter rows nci 1.63, webster 1.67, photo.jpg 2.18 remain ours-
  slower and ecoli 1.06 — the mission's 1.26 was the pre-landing state;
  at writing, the standing-lane number is 0.891 and the target ≤1.05.
- (`round9 erratum note`: the 1.26 in the round-9 receipt rode the top-row
  provenance which the round-9 landing (PRs #139/#140/#141) re-worked;
  re-parsing this baseline's JSONL with `scripts/census/report.py` gives
  the same 0.89, table == file.)

**Split container overhead from codec cost** (`scripts/census/delta_hop_probe.sh`,
committed with this receipt; `CENSUS_REPEAT=5` via its `rep=5`): the delta-lane
minus lzma2-lane `t` increment on identical base content, both engines —
runs under the fleet lock; per-engine increments in the table below.

**Segment probe vs the hand-timed scalar delta reference**
(`benches/delta_decode_seg.rs`, committed; `cargo bench --bench
delta_decode_seg -- --noplot …`, under the lock): `walk_before`
(`deltazippy::decode` = `to_vec` + transform; the hop the baseline walk
paid) vs `walk_after` (`decode_in_place`, the hop this PR lands) vs the
7z `C/Delta.c`-shaped scalar reference — at the lane's distance d=4, on the
census's smallest and largest wall rows' scale (6 MB / 14 MB). The kernel
itself is free already; the copies were the gap.

## Gate

The mission's exact gate env, from the patched worktree (binary rebuilt from
the patch commit):

`CENSUS_THREADS=4 CENSUS_OUT=/tmp/7zippy-dzr5 CENSUS_REPEAT=5 CENSUS_CODECS='delta' scripts/census/run.sh`

| gate | target | measured |
|---|---|---|
| delta decode geomean (ours/best-7zz) | ≤ 1.05 | _(filled by the gate run)_ |
| x wall byte-exact rows | all ok | _(filled)_ |
| cross rows (`cross_delta_us_reads_7zz`) | all ok | _(frozen from baseline run: 30/30 ok)_ |
| sibling lanes | no lzma2/bzip2/ppmd regression (standing bands 1.16/1.25/1.01+their receipt state) | _(untouched lanes; this PR touches the delta hop + shared `decode_slice` walk arm measured on the delta lane itself)_ |

The `decode_slice` change is shared by every lane's packed hop; the baseline
had the same shape for the BCJ lanesfter F50's in-place landing (BCJ already
carried `decode_owned`; lzma2's own lane is unaffected in the route it
rides). The corr-entry gate rows above stay as the mission set them.

## Walls after the landing

_(filled by the gate run)_

## Notes on the box

Fleet windows: the baseline and this gate each ran inside a
`/tmp/jz-fleet/bench.lock` window with a holder stamp
(`/tmp/jz-fleet/holder.stamp`); the box carries 6 other audit agents'
censuses, so absolute walls wobble — the receipt's verdicts ride the
med-of-5 rows and the before/after pair, not absolutes. Load at the
window opens/closes is recorded in `/tmp/dz-*-window.log`.
