# Round-17 re-break, thirteenth pass: **BROKEN**

The unknown-ID gate (K1) and the compound walk (K2) held. The BCJ2 claim (K3) did not: reading 7zz's BCJ2 archives works, but writing them corrupts realistic input. I also found one new class on the same gate and two smaller divergences.

I changed nothing in the repo. I built the merged head `5ddb2c7` into `target/release/7zippy` and ran every sweep against that binary. `/tmp/e16/h.py` pointed at a different checkout (`7zippy-sevz`), so I copied the infra to `/tmp/e17` and repointed it. Both 7zz builds (23.01 and 25.01) were the oracle.

## Survived

| Claim | Attack | Result |
|---|---|---|
| K1: the nine `a9.py` shapes plus fresh unknown IDs | `W=/tmp/e17/wa9 python3 a9.py` | r16 had 120 `ROW` lines; this head has 18 (see B3 and B2 for what they are). Every unknown-ID row (`0303ffff`, `0303011c`, `0303011b`, `7f`, `06f10702`, `06f10801`) is now clean. |
| K1: new invented IDs | `/tmp/e17/a10.py`: 46 IDs × 2 archives (`bcj→lzma2` chain and plain `lzma`) × props kept/dropped × per-slot and all-slot × 1/3 folders × `x`/`t`, 2208 cases against both 7zz builds | Zero flagged rows on any unknown ID: `03030101`, `0303010101`, `030301`, `0303`, `0301`, `2121`, `2100`, `040107`, `0303ffff`, `0303011b`, `0303011c`, `7f`, `7fff`. |
| K2: 2894 compound cases | `W=/tmp/e17/wa4 python3 a4.py` | `cases 2894 bad 1760`. Flags are WORD (641) and WORD+CRCTAIL (1119) only. There are no NOUNSUP, RC or FILES flags. |
| K2: per-member check on the same 2894 cases | `/tmp/e17/a4pm.py`, which parses 7zz's `ERROR: <class> : fN` lines per member and compares them with ours | 0 violations: no CRC FAILED on an unknown-ID member, the Unsupported member sets match exactly, and the `x` file sets match. The 1119 CRCTAIL rows are the documented W7 waiver, where 7zz says `Data Error` and ours says `CRC FAILED` on a flipped member. |
| K3 read side: `7zz a -mf=BCJ2`, 10 configs | `/tmp/e17/bcj2.py` (1/3/4/6/7 members, solid on/off, `-mx=0/1/9`, `-mqs`, lzma/lzma2 main stream) | In all 8 default-topology configs, ours `t`+`x` and both 7zz builds gave `Everything is Ok` with equal bytes. The 2 failing configs are B4. |
| K3 read side: explicit 4-coder topologies | `/tmp/e17/bcj2x.py`: `-m0=BCJ2 -m1..3 -mb0:1 -mb0s1:2 -mb0s2:3` with LZMA/LZMA2/Copy side streams, 1 and 3 members | 12/12 ok on `x` and `t`. |
| Replays | comp16 `/tmp/e17/comp16.py`; pristine `python3 -I pristine.py 130`; a6 stride-1 `sw4.py` XOR 85 on `r9/a6.7z`; fork lane on `fp_lzma1.7z` and `s3n3.7z`, XOR 85/170/255 | comp16 `cases 960 bad 0`; pristine `DONE 130 archives; bad rows 0`; a6 `DONE 512 offsets 0 divergent rows`; fork lane 6 runs of `DONE 14 offsets 0 divergent rows`. |

I did not rerun a1, dict 8232, props, patch 512 or the grids.

## Broken

**B1 — K3 write half: ours writes BCJ2 archives that neither 7zz nor ours can read (the hard class).**
- **Repro:** `/tmp/e17/wr` is a 6-line harness calling `ArchiveBuilder::add_bcj2_file`. The `7zippy a` CLI has no BCJ2 write route, so the library is the only path. Input comes from `exe()` in `/tmp/e17/bcj2.py`, which generates mixed `e8`/`e9`/`0f 8x` x86-like bytes.
- **Output:** `bcj2n.py` shows exe1k, exe5k and exe10k ok. exe20k and exe30k fail, 7zz with rc=2 and ours with rc=1. Ours says: `corrupt folder 0 stream: decoded output is 29876 bytes, sub-stream 0 needs bytes 0..30000`. 7zz says: `ERROR: Data Error : w0.bin`.
- **Rate:** with 24000-byte inputs, 25 of 40 seeds fail (`bcj2m.py`). `bcj2w.py` gave 6 of 8 cases bad, up to 2 MB, multi-member too.
- **What passes:** pure random, zeros, `range(256)` cycles, `e8`-only, `e9`-only, `0f84`-only and text inputs all round-trip. The `layer5` oracle row only sees the easy shapes.
- **Not bisected:** I tried building `8e3ed27` standalone to date the bug, but it failed on sibling path dependencies. So I can't say whether r17 introduced it. Either way, "ours writes BCJ2 archives 7zz reads back" is false.

**B2 — valid ID with a wrong-shaped props blob: 7zz says Unsupported Method, ours says CRC FAILED.**
- **Scope:** 210 of the 531 flagged `a10` rows are NOUNSUP. They involve valid IDs `00` Copy, `03` Delta, `040108` Deflate, `030401` PPMd, `030101` LZMA and `21` LZMA2 sitting in a slot with a foreign props blob.
- **Repros:** `/tmp/e17/repro_{copy,delta,deflate,ppmd}_lzmaprops.7z`. These are a 3-folder `lzma` archive with folder 0's coder ID rewritten and the 5-byte LZMA props kept.
- **7zz:** both builds print `ERROR: Unsupported Method : f0`.
- **Ours, `t`:** `CRC FAILED: f0 … 1 of 3 file(s) failed CRC verification. … CRC failed: file 0 (streamed decode of folder 0): header bff69068, written 00000000`. For Copy the tail is `truncated input: Copy coder: packed size 385 != unpacked size 24301`.
- **Why it matters:** this is the same zero-byte-fold symptom r16 fixed for unknown IDs, reached through the valid-ID door. The props-refusal family in D63 only covers LZMA props bytes ≥225.

**B3 — a real BCJ ID in a non-BCJ slot: ours drops the partial member and tags it CRC FAILED. The STATUS ledger misdescribes these rows.**
- **Repro:** `W=/tmp/e17/wone python3 /tmp/e17/one.py 03030103 0 0`. This patches folder 0's LZMA coder to BCJ-x86 and drops the props.
- **7zz:** `Data Error : f0`, and `x` writes a 6029-byte partial `f0` (all six files exist).
- **Ours:** `x` writes no `f0` (5 files), and `t` adds `CRC FAILED: f0` plus an `N of M failed` tail.
- **Where else it shows:** `a9.out` has 12 such rows (`03030103` and `03030205`, props dropped). The `a8.py` re-run has 4 FILES rows, the same shape through the streamed route (`03030103` and `03030501`, 7zz 3 files vs ours 2).
- **Ledger error:** STATUS.md and the commit say the 18 residual `a9` rows are all "7zz's interactive password-prompt rows". The real split is 12 BCJ rows (this class) and 6 AES rows (`06f10701` with props dropped), where 7zz prompts and a `-p` run was not tried.

**B4 — a valid 7zz archive is false-rejected as Unsupported.**
- **Repro:** `7zz a -mf=BCJ2 -m0=BCJ2 -m1=LZMA:d=1m -m2=LZMA:d=1m -m3=LZMA:d=1m` (configs c4 and c10 in `bcj2.py`). The 7zz method line is `BCJ2 BCJ2 LZMA … LZMA`: a doubled BCJ2.
- **7zz:** both builds read it, `Everything is Ok`.
- **Ours:** `unsupported method [3, 3, 1, 27]`, rc=1.
- **Severity:** exotic, because it needs two BCJ2 coders in one folder. But it is the exact false-reject class the round set out to close.

**B5 — minor: an empty member written through `add_bcj2_file` is silently dropped on extract.**
- **Repro:** `/tmp/e17/wbw/ow2.7z`, a zero-length file written by the BCJ2 builder.
- **7zz:** `x` creates a 0-byte `w0.bin`.
- **Ours:** `x` prints `+ w0.bin … Extracted 1 file(s)` and creates nothing.
- **Control:** a plain archive with an empty file extracts correctly in ours.

## Verdict

**BROKEN**, in three classes: B1 (BCJ2 write corrupts realistic input), B2 (valid-ID wrong-props lands as CRC FAILED instead of Unsupported Method) and B3/B4 (real-ID slot misplacement file-set divergence, doubled BCJ2 false-reject). B5 is minor. Unknown-ID forges (K1) and the compound walk (K2) held across 2208 + 2894 cases. Standing replays are all 0-divergent.

Scripts and outputs are in `/tmp/e17`: `a9.out`, `a4.out`, `a4pm.py`, `a10.py`/`a10.out`/`a10.pkl`, `bcj2*.py`, `repro_*_lzmaprops.7z`, and `comp16.out`/`pristine.out`/`band.out`.
