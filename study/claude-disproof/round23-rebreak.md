# Round-23 external re-break: **BROKEN** (N2, N3 and N4 not closed; hang and N1 closed)

I changed no source. The only things I wrote were `/tmp/r23rev/*` and one new probe receipt, plus the build output in `target/`.

**What I reviewed.** The p19 lane was detached at `a2815b0` (origin/main). The sibling `../lazippier` working tree has no diff against origin/main (`git diff --stat HEAD origin/main` is empty) and contains merge `5c860dd`. The release build has `binary_sha256 = ed77b4b411c9a3a1`.

## Evidence and receipts

- **Probe receipt:** `zfleet probe` wrote `/tmp/fleet-tools/DL/zfleet-DL-a2815b0-1797262642.jsonl`, digest `fc3b714206dd014e`, with `binary_sha256` printed.
- **Rows at 0 diverging:** pristine130, exh_lzma, exh_lzma2, exh_delta, patch512, comp16, props300 and fork are all 0. `a4_compound` is `[23,3,3,1760]`, unchanged at the D65 wording class. No standing row increased.
- **Binary identity:** zfleet builds and records `7zippy-disproof`, not p19. Its binary hash, `ed77b4b411c9a3a1`, is identical to my p19 build, so that is the reviewed tree.
- **Stale-binary hazard (infra, not the product):**
  - `e16/h.py`, `e17/h.py` and `r22x/lib.py` hardcode `7zippy-sevz/target/release/7zippy`. That binary is dated 14:01, before the merge, with sha `e626494cb6ca5ee4`.
  - So the receipt's `fork`, `a4_compound` and `comp16` rows, and every `/tmp/r22x` script (lastbyte, b3, c1n and the rest), measured a pre-merge binary.
  - The receipt's `binary_sha256` therefore does not describe those rows. `zfleet`'s own caveat line admits this, but no gate checks it.
  - I re-pointed private copies of the scripts (`/tmp/r23rev/*`) at the p19 binary and re-ran: `a1.py` gives 144 cases, bad 0. `a4.py` gives 2894 cases, bad 1760. `comp16.py` gives 960 cases, bad 0. The standing rows hold on the true binary.

## Claim by claim

**HANG: SURVIVED.**
- `lastbyte.py` (12 deflate rows) completes in 0.95 s total with no TIMEOUT.
- My sweep flipped every packed byte, including first bytes, with xor 01/80/ff/24, on deflate and deflate64, over 4 data shapes (text, random, RLE, mixed). That is `hh.py`, 60028 runs, **0 hangs** at a 5 s cap, none slower than 1 s.
- 51 runs exit 0. All 51 also exit 0 under 7zz, so there are no lenient accepts.

**Residual that stays open (not a hang).** 5 of the 12 deflate last-byte rows still diverge from 7zz on file set.
- Example: deflate, last-1 byte, xor 0x01.
- 7zz exits 2 and delivers `a.bin` at 8000 bytes. Ours exits 1 with `invalid raw DEFLATE data` and an empty output directory.
- This is deliver-then-error missing in the vendored decode path. Round-23 only claimed the hang.
- The PPMd 3/12 accepts remain, as triaged.

**N1: SURVIVED.**
- `t1.7z`: 7zz exits 2 and delivers `f1.bin` at 3120. Ours exits 1 and delivers `f1.bin` at 3120.
- `l2c.py`: all rows equal, including `u100+lzma-trunc` = `(True,'DATA',[100])` on all three tools.
- Wrong-password sweeps on AES + LZMA2 (uncompressed-chunk shapes, including `-mhe=on`) show 0 divergence at 40/60/60 passwords (`pwsweep.py`).

**N2: BROKEN.**
- `b3.py` seeds 1001 and 2002, main codec LZMA and LZMA2, reports nonzero rc-divergence.

| Run | Divergent streams (solid / nosolid) |
|---|---|
| LZMA 1001 | nosolid s2, s3, s7, s8, s11, s12 |
| LZMA 2002 | nosolid s2, s4, s7, s8, s12, plus solid s3 |
| LZMA2 1001 | nosolid s2, s3, s7, s11 |
| LZMA2 2002 | solid s3 and nosolid, same pattern |

- Every row is a last-byte flip (`ps-1`). That is 24–28 rows per nosolid run (4 xor values per stream), plus 4 solid rows in the seed-2002 runs.
- Ours exits 0 with all four files, and both 7zz builds exit 2 with Data Error. The class extends beyond the claimed s2/s3/s7/s11 to s4, s8, s12 and the solid rc stream (s3).
- Offsets 0–9 stayed clean (they appear in no BAD line).
- Hand reproducer, `/tmp/r23rev/n2_s2last.7z` (sha256 prefix `400348418db86b35`): 7zz 23.01 and 25.01 both give `ERROR: Data Error : #0`, rc=2. Ours: `7zippy x -ood` exits 0 with 4 files.
- Commit `a2815b0` itself describes N2 as "nosolid residual on lzma-rust2's lane (8/1376 …)". The "CLOSED" framing overstates it.

**N3: BROKEN.**
- `n4_e1.7z`: 7zz delivers `r.bin` 150000 and `t.txt` 46608, with Data Error on `t.txt` and `u.bin`. Ours delivers `t.txt` at 90000.
- That is the claimed 43,392 extra bytes, still emitted.
- A fresh `b4.py` run confirms it: solid chunk 4, 0xe0→0xe1 and 0xe0→0xe2, ours `[150000, 90000]` against 7zz `[150000, 46608]`.
- The commit text says N3 is "root-caused … the r24 slate", so it was deferred, not fixed. The nosolid rows and E3+ are fine (`b4.py` Counter: nosolid True 234, solid True 232, solid False 2).

**N4: BROKEN against the "9 rows must match or carry a receipted note" bar.**
- `c1n.py` bcj_delta_lzma has 9 rows where file sets or rc differ from 7zz:

| Slot | Mutation | rc | 7zz delivers | Ours delivers |
|---|---|---|---|---|
| solid slot 1 | deflate / deflate64, noprops (2 rows) | both fail | 1 file of 1 byte | nothing |
| nosolid slot 1 | deflate / deflate64, noprops (2 rows) | both fail | `[1, 7300, 6800]` | `[7300, 6800]` |
| AES slots, nosolid slots 0–2 (5 rows) | aes keep / noprops | 7zz PW error | nothing | `[7300, 6800]` |

- The AES rows are the possibly-intentional class, but I found no receipted note for them. A grep for the bcj_delta_lzma rows only turns up `round22-rebreak.md:81`, my own bank of the finding.
- Also uncovered by any claim: `arm64_l2` has 46 file-set divergences, mostly "7zz delivers files, ours nothing" (for example solid slot 0 copy noprops, 7zz 9941 bytes against ours empty). The AES-slot rows recur in every chain (ia64, delta1, swap2, ppc, sparc and arm_l2), 3–4 each.

## Boundary hunt

- **Deflate fix surface:** 0 hangs, first-byte and deflate64 included (sweep above). The file-set residual above is the only gap.
- **N1 under AES wrong password:** held (0/160 divergences across the three sweeps).
- **BCJ2 trailing branch after the N2 finisher:** this is where N2 fails. A last-byte flip of a trailing sub-stream is still accepted, in 6 of 16 nosolid streams and in solid s3 for seed 2002.

## Verdict

**BROKEN**, in three classes:
1. N2: a last-byte flip in a BCJ2 sub-stream is accepted (rc 0) where both 7zz builds fail.
2. N3: the 0xE1/E2 over-delivery is still emitted on its own named repro (90000 against 46608).
3. N4: 9 bcj_delta_lzma rows diverge, with no receipted intentional-difference note. The arm64 chain class (46 rows) and the deflate last-byte file-set (5 of 12 rows) sit beside it, outside the round's claims.

**Survived:** the HANG claim, N1, and every standing row on the true binary. Fix the `sevz` hardcoding in the row scripts, or have `zfleet` check each row's binary hash, before the next round counts those rows.
