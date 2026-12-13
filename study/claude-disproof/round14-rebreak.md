# Round-14 re-break, tenth pass: **BROKEN**, one class

The merged head is `b935e63`, built release. The class is the LZMA1 dictionary-size field, which is part of the props blob. The main G1 claim, all 225 lc/lp/pb combos, held. All the standing surfaces I replayed held too.

## Finding: LZMA1 dict-size field below 4096 behaves differently from both 7zz builds

7zz clamps a dictionary size below 4096 up to 4096, so its window is never smaller than 4 KiB. Ours uses the literal field value as the window. That diverges in both directions.

**Repro.** I built a pristine `-m0=lzma:d=64k:fb=8 -mhc=off` archive from a 3000-byte `a`/`b` file. Then I patched coder-props bytes 1..4 (the dict size), fixed both header CRCs, and ran `t` on both 7zz builds and ours. Script: `/tmp/r14/sm/` plus the inline Python.

| dict field | 7zz 23.01 | 7zz 25.01 | ours | |
|---|---|---|---|---|
| 1 | rc 0 | rc 0 | rc 1, `distance 1 exceeds available window (1)` | **false reject** |
| 2 | rc 0 | rc 0 | rc 1, `distance 7 exceeds available window (2)` | **false reject** |
| 100 | rc 0 | rc 0 | rc 1, `distance 171 exceeds available window (100)` | **false reject** |
| 4095 | rc 0 | rc 0 | rc 0 | match |
| 4096 | rc 0 | rc 0 | rc 0 | match |
| 0 | rc 0 | rc 0 | rc 0 | match |

The rows above use short-distance data, so 7zz's clamped 4 KiB window covers every match.

The reverse direction uses the round-12-style pristine fixture `/tmp/r14/wp/b_lzma.7z`, which has matches at distance 4845 (`/tmp/r14/dict0.7z` after patching dict to 0, header CRCs fixed):

- **dict = 0:**
  - 7zz 23.01 and 25.01 both report `ERROR: Data Error : f.bin`, rc 2, with `Method = LZMA:0m`.
  - Ours reports `Ok: f.bin` on `t` and rc 0.
  - Ours treats 0 as "no window limit", so it accepts an archive that 7zz rejects (**false accept**).
- **dict = 1, 4095, 4096:** both sides reject with a data error, so those rows match.

The same sweep on LZMA2's dict byte (0..63, `/tmp/r14/sm/s2.7z`) had zero mismatches, so the problem is LZMA1 only. The dict-size handling lives in the lazippy decoder, not in 7zippy's own `src/`. I did not trace it further.

This is a hand-forged-header class. 7zz's own encoder never writes a dict field below 4096, and round-14's `props13` sweep varies only the props byte, so it can't see this.

## Second finding (label class, not a verdict flip): a bad props byte is reported as corruption

For props byte ≥ 225 (out-of-range lc/lp/pb; lc=9, lp=5 or pb=5 cannot be encoded in the byte, so the nearest forgeable boundary is 225..255):

- **7zz 23.01 and 25.01:** `ERROR: Unsupported Method : f.bin`, rc 2.
- **Ours, `x`:** `coder error: LZMA backend error: corrupted LZMA stream — coder props exceed the maximum encoding`, rc 1.
- **Ours, `t`:** also prints the stdout line `CRC FAILED: f.bin` (`/tmp/r14/pv225.7z`, `pv255.7z`).

The verdict matches, so the rc parity the sweeps score holds. The class does not match, though: "Unsupported" versus "corrupted stream" plus a CRC-failure line for a props refusal. G1's "SAME class" wording is therefore too strong for this row.

The unknown-method-ID row (`/tmp/r14/unkid.7z`) behaves the same way: 7zz says Unsupported Method, ours prints `CRC failed ... written 00000000`. That looks pre-existing and is the same mislabel family, so I'm listing it with this finding.

## Claims that SURVIVED

| Check | Command or script | Result |
|---|---|---|
| **Independent props sweep (own generator)** | `/tmp/r14/sweep.py`: lc 0..8 × lp 0..4 × pb 0..4 = 225 combos, random payload entropy 0..3 and sizes 1..300000, `x` and `t`, vs both 7zz builds | 300 archives, 0 bad rows. All 225 LZMA1 combos accepted by 7zz and by ours. 7zz refuses to generate LZMA2 with lc+lp>4 (rc 2), so those can't be pristine rows. |
| **Props byte 0..255 patched in place, LZMA1 and LZMA2** | `/tmp/r14/patch.py`: header CRCs refixed for LZMA1, first LZMA2 chunk props byte patched | 512 archives, 0 rc or class mismatches between the two 7zz builds and ours (`x` and `t`). No "LZMA2" text appears on any LZMA1 row. LZMA1 props ≥ 225 is refused 31 times. LZMA2 chunk props with lc+lp>4 is refused 31 times, labelled `LZMA2 backend error … (LZMA2:3) — LZMA2 chunk props exceed…`. Only the label finding above applies. |
| **Compound shapes: rare LZMA1 props + eos on/off + solid on/off + 1..6 members + AES (`-mhc` on, `-mhe=on`) + BCJ/Delta filters, plus flips and truncation** | `/tmp/r14/comp.py` ×4 seeds (2..5), 150 archives each | 750 cases each (3000 total), 1500 `x`/`t` runs each (6000 total), 0 mismatches. Compared rc across 7zz 23.01, 7zz 25.01 and ours, extracted file name/size/md5, and partial-output sizes on failures. |
| **Label sweep** | Sweep plus `patch.py` stderr checks | Neither LZMA1 failures nor pristine rows carry an LZMA2 tag. LZMA2 rows carry the correct LZMA2 tag. |
| **Pristine family** | `/tmp/r14/pristine12.py 120` (same cases as before, pointed at the merged build) | 120 archives, 0 bad rows. |
| **Replay: fork grid** | `fork.sh` (45 grids) | 45 × `DONE 14 offsets 0 divergent rows`. |
| **Replay: wide grid** | `wide.sh` (stride 3, 4 archives) | 3 × `DONE 114` plus 1 × `DONE 171`, all 0 divergent rows. |
| **Replay: AES chain lane** | `grids.sh` (a6, b3 pw, b2 pw, b3_lzma1) | `DONE 40 offsets 0 divergent rows` for b3_lzma1; the other three chains ran clean. |
| **Hand check** | `7zz a -m0=lzma:lc=8:lp=4:pb=4:eos=on`, then ours `e` and `l` | Round-trips byte-identical; `l` shows size and CRC correctly. |

The replay divergence check in `sw4.py` compares against 7zz 23.01 only (the `7zz` on PATH). The 25.01 build was compared in the sweeps above, not in these replays.

## Not covered

- I did not run the eos13/own-encoder/tail/C4 `x -f IDX` scripts again. The compound sweep plus `pristine12` stands in for those surfaces, not the exact rows.
- I did not test LZMA1 props with `-mhc` header compression and rare props on the header's own LZMA stream, because 7zz always writes the header with default props.
- Props bytes 1..4 as a dict size ≥ 4 GiB are covered only for the single `0xffffffff` value in `/tmp/r14/dict.py` (rc parity held there).

## Verdict: BROKEN

- **Class 1:** an LZMA1 dict-size field below 4096. Ours rejects valid archives for dict 1..4095 when matches reach beyond the literal window. It also accepts dict = 0 where 7zz rejects. Fix: clamp the field to 4096 the way 7zz does.
- **Class 2:** the props-refusal class and wording (props byte ≥ 225 and unknown method ID). Ours says "corrupted stream" plus `CRC FAILED`, where 7zz says "Unsupported Method". The rc matches.

G1's main claim — all 225 lc/lp/pb combos rc-parity against both 7zz builds — survived, as did the r9–r13 standing surfaces I replayed. Round-14 closed the lc+lp>4 class, but it didn't audit the rest of the 5-byte props blob.

No files in the repo were changed. Scratch artifacts are under `/tmp/r14`.
