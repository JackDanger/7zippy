# Round-20 re-break of the extract-idx CRC ladder (PR #171, `0d2b82b`)

**Verdict: BROKEN.** Five classes still diverge from both 7zz builds. Two of them (AES cycles 0x3f, PPMd order/mem above the limit) are in bands the landing claims are closed. A third (BCJ2 member overrun on `repro_bcj2_flip_s1`) is a claimed-closed case that still fails.

Every sweep below ran against a fresh `cargo build --release` of HEAD (`target/release/7zippy`, built 06:16). I compared it to 7zz 23.01 (`/usr/local/bin/7zz`) and 25.x (`/tmp/adv/bin25/7zz`). The scripts are copied to `/tmp/e20`, and the repro archives are `/tmp/e20/repro_*.7z`.

## Newly found, or still open and not admitted by the landing

**N1. AES cycles byte 0x3f combined with salt/iv flags: ours says Unsupported, both 7zz builds say Wrong password.**
- Command: `aes.py` (the 4805-case b0 × b1 × {len-1, len, len+1} grid, ours vs both 7zz). This is the same grid as `aesr20.py`, so the "cycles>24 Unsupported" claim is wrong at exactly 0x3f.
- Output: `cases 4805 diverge 18`. All 18 rows are `{23: WRONGPW, 25: WRONGPW, ours: UNSUP}`, with b0 ∈ {0x7f, 0xbf} and low bits 0x3f.
- Repro `repro_aes_7f006b.7z` with `-ppw`:
  - 7zz 23.01 and 25.x: `ERROR: Data Error in encrypted file. Wrong password? : a.txt` (and b.bin, c.x86).
  - 7zippy: `unsupported method [6, 241, 7, 1] (AES-SHA256)`.
- The bare no-flag byte `3f` agrees across all three, so the cycles check fires in the wrong place only when the flag bits are set.
- Same pattern for `bf11f8010203`.

**N2. PPMd order > 64 and mem > 0xFFFFFFDB: ours says "Wrong PPMd parameter", 7zz says Unsupported Method.**
- Command: `exh.py ppmd` (order 0–255 plus the mem sweeps), and `ppt.py`.
- Output (exh): `ppmd cases 324 flagged 266 Counter({WORD: 191, FILES: 75})`. The 191 WORD rows are o=65..255, all `{7zz: UNSUP, ours: PW}`.
- The repo's own table, as the STATUS.md row describes it, covers order<2, mem<2^11, mem==MAX and zeros. It misses the upper bound.
- Repro `repro_ppmd_o65.7z`:
  - 7zz: `ERROR: Unsupported Method : a.txt`
  - 7zippy: `coder error: PPMd backend error: Wrong PPMd parameter`
- `ppt.py` shows the same for `oO_mffffffdc`: 7zz is rc2 UNSUP, ours is rc1 PW.

**N3. BCJ2 member overrun is not closed on `repro_bcj2_flip_s1.7z`.** The landing says "b.bin 28490 → 2500", but it persists.
- Command: `x` on `/tmp/e19/repro_bcj2_flip_s1.7z`, comparing the output file sizes.
- 7zz 23.01 and 25.x: rc2, files 25990 / 2500 / 1612 / 0.
- Ours: rc1, files 25990 / **28490** / **30102** / 0. Members b.bin and c.x86 are written far past their declared sizes. The error is `corrupted LZMA stream: range coder stream-end state is not zero`.
- The `bcj2s.py` flip sweep gives the same sizes in 16 more s1 rows, for example `s1@0.1^1`: 7zz `[25990,2500,828,0]` vs ours `[25990,28490,29318,0]`.
- The landing lists only s2/s3/s0 as held back, so s1 is claimed closed.

**N4. Filter-slot non-LZ forge: R5 garbage-write class is still open when the LZMA slot of a filter+LZMA chain is forged.**
- Command: `chain.py`, plus my own sweep over 5 filters × {lzma, lzma2} × {solid, nosolid} × 4 forged ids (80 cases).
- Output: `cases 998 flagged 184`, of which `FILES: 20`. In 12 of those, ours writes the full member set (`[25990,2500,2700,0]`) where 7zz writes only `[0]` (solid) or `[2500,2700,0]` (nosolid).
- My sweep: `80 16`. All 16 divergences are the LZMA (not LZMA2) slot forged to deflate or bzip2 under sparc, arm, bcj or ppc, solid or non-solid.
- Repro `repro_slot_deflate.7z` / `repro_slot_bzip2.7z` (sparc+lzma, slot 1):
  - 7zz (both builds): rc2, `Data Error : a.txt`, only `e.empty` written.
  - 7zippy: rc1, `invalid raw DEFLATE data`, but a.txt (25990), b.bin and c.x86 are all written to disk.
- `scripts/r20_sweeps.py swap` reports `diverge 0`, but it only swaps coder 0 of an lzma2+sparc chain, so the sweep never hits this arm.

**N5. Partial-output size parity on non-LZMA single coders (claim 4) is unchanged from round 19.**
- `flips.py`: `cases 630 flagged 83`, which is `{bzip2 FILES 36, ppmd FILES 28, deflate FILES 10, lzma2/bcj_l2/delta_l2 RC 3 each}`. The 36 + 28 + 10 = 74 FILES rows are the same count as the round-19 74/630.
- Example: `ppmd solid 0 @0.8 ^01` is 7zz `[25990,2500,2210,0]` vs ours `[4539,0]`.
- PPMd partials also appear in N2's 75 FILES rows: o=2 gives 7zz a.txt 9270 vs ours 4539. The same pattern holds in the `ppt.py` `o2_mO` and `o16_mO` rows (`7zz a7600,…` vs `ours a3755`).
- The landing admits this as held back ("C3/C7 PPMd/Deflate partial-output synthesis"). The bzip2 partial arm did not move the `flips.py` numbers, so the C7 claim is not visible in the sweep.

**N6. BCJ2 forged/corrupt sub-stream walk: still 147/306, identical to round 19.**
- `bcj2s.py`: `cases 306 flagged 147 Counter({FILES: 147})`.
- Breakdown by flipped stream: s3 36, s2 32+4+2, s0 29+2+2+1, s1 15+1, plus the forced sub-coder ids.
- In nearly every case 7zz delivers the leading members (for example `[25990,2500,2700,0]` on `s3@0^1`) and ours delivers only `[0]`.
- The `id_*_np` forces are the same: `id_copy_np` is 7zz `[25990,2500,2700,0]` vs ours `[0]`, and `id_bzip2_np` and `id_deflate_np` give the same result.
- The landing only claims the span-clip and the AES+BCJ2 cipher graph. The walk-parity class is not closed, and the s1 member overrun from N3 is part of it.

**N7. LZMA2 control bytes 0xE1–0xFF: still accepted.**
- `/tmp/e19/repro_lzma2_ctrl_flip.7z`: 7zz rc2 with 25990/2500/2700/0 written, ours rc0 with the same four files.
- The landing admits this as held back (a guard was reverted).
- `exh.py lzma2` over props 0–255 is 0 flagged. That covers the props byte only, not the control-byte stream face.

## Claims that survived

- **Claim 1 (AES), apart from N1.** The length arithmetic (`len == 2+salt+iv`; length 1 when b0&0xC0==0) matches both 7zz builds on 4787 of the 4805 grid cases. The wrong-key and empty-props wording matched too. The `aes3.py` b0/b1 pair family: 0 `DIVERGE` lines.
- **Claim 5 (pristine AES+BCJ2).** `repro_aes_bcj2_pristine.7z` with `-ppw`: 7zz 23.01 and 25.x give rc0 / 44000 bytes, and ours gives rc0 / 44000 bytes. Class 8 is closed.
- **Props-byte families for lzma, lzma2 and delta.** `exh.py lzma`: 288 cases, 0 flagged. `exh.py lzma2`: 256 cases, 0 flagged. `exh.py delta`: 256 cases, 0 flagged.
- **Claim 6 (b3 forge battery, 1257 cases).** `b3run.py` flagged 889, against 892 in round 19. Only 12 rows changed class, and all 12 are `bcj2E_*` rows moving from FILES23/FILES25/WORD to WORD. The remaining flags are the same wording and partial families. That is the entire movement for the AES+BCJ2 half.

## Not done
I did not replay "pristine 130", "comp16 960", the fork lane, a stop-band or the dict-forged 8232. Their scripts weren't in `/tmp/e19` or the repo scripts, and I didn't want to substitute a different sweep and call it a replay. `b3run.py` (1257 cases) is the only replay I ran.

## Assumption ledger
- 7zz is the oracle: both builds agree on every N1–N4 row (rc and file set).
- The harness maps our CRC wording to Wrong password on the AES lane (as the repo's `aesr20.py` does), so N1 is a genuine Unsupported-vs-Wrong-password mismatch.

## Disproof rows
| D | Claim | Attack | Result |
|---|---|---|---|
| D1 | AES grid parity | `aes.py` (4805) | **Refuted** (N1: 18 rows at cycles 0x3f) |
| D2 | PPMd value-invalid table | `exh.py ppmd`, `ppt.py` | **Refuted** (N2: o>64 and mem>0xFFFFFFDB) |
| D3 | BCJ2 member overrun closed | `x repro_bcj2_flip_s1.7z` | **Refuted** (N3: 28490/30102 vs 2500/1612) |
| D4 | Filter-slot non-LZ garbage gone | `chain.py`, 80-case slot sweep | **Refuted** (N4: 16/80) |
| D5 | BCJ2 walk parity | `bcj2s.py` | **Refuted** (N6: 147/306, unchanged) |
| D6 | Non-LZMA partials | `flips.py` | **Refuted** (N5: 74/630, unchanged; admitted held back) |
| D7 | LZMA2 0xE1+ | `repro_lzma2_ctrl_flip.7z` | **Refuted** (N7, admitted held back) |
| D8 | AES+BCJ2 pristine | `x -ppw repro_aes_bcj2_pristine.7z` | Survived |
| D9 | lzma/lzma2/delta props | `exh.py` ×3 | Survived (0 flagged in 800 cases) |

I changed nothing in the repo. My files are under `/tmp/e20` only.
