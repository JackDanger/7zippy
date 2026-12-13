# Round-16 re-break, twelfth pass: BROKEN

Two classes broke, and the second one is the one the round-16 claim says is closed.

I changed nothing in the repo. Everything I wrote is under `/tmp/e16` (`h.py`, `a1`–`a9.py`, `repro_*.7z`). The head is `ab99780`, and I rebuilt `target/release/7zippy` from it.

## Class 1: unknown IDs with the `03 03` prefix still reproduce the round-15 symptom

**Claim refuted:** "every forge shape refused with the Unsupported Method class, no CRC-FAILED tail anywhere."

**Cause:** the new gate in `src/read.rs` (`streamed_folder_prefix`) only fires on `Err(UnsupportedMethod)` from `pipeline::coder_for`. `src/pipeline/dispatch.rs:165` has a catch-all, `[0x03, 0x03, ..] => missing_coder("BCJ family")`, which returns `MissingCoder`. Any unknown ID starting `03 03` therefore falls through the gate and gets decoded as a corrupt folder.

**Minimal repro:** a 7zz-made six-folder non-solid LZMA archive with folder 2's coder ID rewritten to `03 03 ff ff`. The header is rebuilt with its length and CRC fixed. The file is `/tmp/e16/repro_0303.7z`.
```
ours  t : 1 of 6 file(s) failed CRC verification.
          7zippy: CRC failed: file 2 (streamed decode of folder 2): header 602a6fb8, written 00000000   rc=1
7zz23 t : ERROR: Unsupported Method : f2   (7zz 25 identical)
```
This is the round-15 H2 bug verbatim.

**Sweep:** `/tmp/e16/a9.py` ran 144 cases and 120 diverged. Each of these IDs gave 12 diverged rows (folder 0, folder 2 and all six folders, with and without props, on `x` and `t`):
- `0303`
- `03037f`
- `0303ffff`
- `0303011c`
- `0303ffffffffff`
- `03030a01`
- `03030205`
- `0303011b`
- `03030103`

The last four are valid IDs forced into the wrong slot. In each of those 120 rows ours says `CRC,HDR … written 00000000` where both 7zz builds say Unsupported Method (or DATA for some valid-ID rows). rc matches (both nonzero), but the class does not. These IDs were absent from the round-16 fixtures, from `comp.py`, and from my own earlier ID set.

**Filter-chain variant:** `/tmp/e16/a8.py` replaces one coder of an LZMA2+BCJ chain.
- **`0303011c` replacing the head coder:** ours gives `CRC,HDR … written 00000000`; 7zz gives Unsupported Method.
- **`0303011c` replacing the filter slot:** ours reports `coder 'BCJ family' is recognised but not enabled`. On `x` the file count also diverges, 3 for ours against 2 for 7zz (a `FILES` flag).

This is the same arm.

## Class 2: unknown-ID shapes compounded with another failing folder

Method: `/tmp/e16/a4.py` builds six-folder archives with a per-folder state (ok, unk1, unk3, dict forged low or zero, props 225, props 0xff, payload byte flip). It ran 2894 cases against 7zz 23.01, 7zz 25.01 and ours. 2190 rows diverged, but most are aggregate-class differences (see the next paragraph). The problem rows are the ones where ours drops or mislabels the unknown-ID member:

- **Folder 0 data error, folder 2 unknown ID** (`/tmp/e16/repro_compound.7z`):
  ```
  7zz23/25  t,x: ERROR: Data Error : f0 | ERROR: Unsupported Method : f2   rc=2
  ours      t  : CRC FAILED: f0 | CRC FAILED: f2 | 2 of 6 failed ...
                 7zippy: coder error: ... distance 1825854 exceeds available window   rc=1
            x  : the DATA error line only; the Unsupported class is lost
  ```
  `CRC FAILED: f2` is the CRC-FAILED tail on an unknown-ID member. The file-set parity on `x` holds.
- **How many rows lose the class:** 430 `x` rows and 430 `t` rows show 7zz reporting Unsupported while ours does not. That includes rows with props 225 or 0xff after an earlier data failure.
- **The waiver does not cover this.** D64's waiver text talks about the per-member CRC line on a plain mid-stream data error. This is the CRC line landing on a member that 7zz labels Unsupported.
- **Aggregate caveat:** a further 641 `x` and 641 `t` rows differ only because 7zz prints one line per failing member and ours prints one first-error line on `x`. That is the W7 per-member class, so I am not calling those new.

## Secondary findings

- **Misattribution on pure unknown-ID forges.** With only folder 2 forged (`/tmp/e16/repro_mask.7z`), 7zz prints `Unsupported Method : f2` alone. Ours `t` prints `Unsupported Method` for f0, f1, f2, f3, f4 and f5, so the healthy members are mislabelled. This contradicts D64's "per member" claim. It also hides a later data error: with a bad folder 4 as well, ours reports Unsupported for all six and never mentions f4's Data Error. rc, class and extracted files still match.
- **7zz-made BCJ2 archives are rejected, which is not unknown-ID related.** Reproduce with `7zz a -ms=off -mf=BCJ2 x.7z file`, then `7zippy t x.7z`:
  ```
  7zippy: ... invalid header: folder packed-stream indices [2, 6, 1, 0] do not name the unbound input streams [0, 1, 2, 6]   rc=1
  7zz 23.01 and 25.01: Everything is Ok
  ```
  - `validate_pack_index_set` in `src/container/folders.rs` demands ascending order, which 7zz does not write.
  - The check dates from commit 2328367, 2026-12-09.
  - The committed `bcj2_lzma.7z` fixture passes only because it has a different layout.
  - That is a false reject of a valid 7zz archive, and the oracle suite has no 7zz-default BCJ2 round trip.
- **AES with no `-p`.** Ours prints per-member `CRC FAILED` lines plus `coder 'AES+SHA-256' is recognised but not enabled (compile with the matching feature flag)`, even though `aes` is a default feature. With the correct password I found 0 divergences across every AES × unknown-ID shape.
- **AES with a wrong password plus an unknown ID in a later folder.** Ours stops at folder 0 with a Data/HDR error. 7zz continues and reports `Unsupported Method` for the unknown folder too.
- **Member selection.** Ours supports no `-f IDX`-style selection (`extract supports only whole-archive extraction (Phase 1)`), and `t f0` ignores the selector. That differs from 7zz, which returns rc 0 for `t f0` on an archive with an unknown folder elsewhere. I treat this as a standing scope limit, not new.

## What survived

- **Plain IDs.** `/tmp/e16/a1.py` ran 144 cases: IDs of 1, 2, 3, 4 and 8 bytes plus the `030109` near-miss, with and without props, in folders [2], [0], [5], [1,3], [2,4] and all six, on `x` and `t`, against both 7zz builds. 0 diverged.
- **Chains and AES with a password.** `/tmp/e16/a3.py` ran 4200 cases over 13 configs. These included BCJ+LZMA2, BCJ+LZMA, Delta+LZMA2, LZMA2, LZMA with eos on, BZip2, Deflate, PPMd, Copy, solid BCJ+LZMA2 and AES+LZMA/LZMA2/BCJ+LZMA2, with an unknown ID at every coder index. Excluding the AES no-password and wrong-password rows and rows from my own duplicated-selector artifact, 0 diverged on non-`03 03` IDs. With the correct password, 0 diverged. The "bcj2" config in `/tmp/e16/a6.py` is invalid because of the BCJ2 bug above.
- **Standing surfaces on the merged head:**
  - `comp16.py` (the `comp.py` rerun) shows `cases 960 bad 0` (`/tmp/e15/comp16.out`).
  - `gen16.py` shows `rows 8232 diverging 0`.
  - `thr16.py` shows `bad 0`.
  - The 225-combo props sweep (`/tmp/r14/sweep.py`) shows `DONE 300 archives bad 0`.
  - The patch family (`/tmp/r14/patch.py`) shows `DONE 512 bad 0`.
  - `pristine.py 130` shows `bad rows 0`.
  - `grids.sh` shows 114 and 40 offsets, 0 divergent.
  - The `fork`, `tail` and `wide` replays had 0 divergent among the 32, 9 and 2 `DONE` lines that finished before I killed them (`R_fork.out`, `R_tail.out`, `R_wide.out`). `R_band.out` finished none.
  - So those four replays are partial; I did not run them to completion.
- **CRC-tail-on-DATA waiver.** The numbers match what I measured: both 7zz builds print one `Data Error` while ours prints the per-member walk. The waiver is honestly stated for plain data errors. It does not stretch to unknown-ID members.
- **Receipt note.** D64 says "the 1-byte forge truncates the header for both engines." That only holds for a naive in-place byte substitution. With the header rebuilt, 1-byte IDs parse for all three tools and ours refuses them correctly.

## Disproof rows for the receipt

| D | Claim | Attack | Result |
|---|---|---|---|
| D64-a | No unknown-ID forge carries CRC-FAILED | `/tmp/e16/a9.py` (`03 03 ..` IDs), `repro_0303.7z` | **REFUTED** (120 of 144 rows; root cause `dispatch.rs:165` plus the gate's `matches!(UnsupportedMethod)`) |
| D64-b | Same, on compounds | `a4.py`, `repro_compound.7z` | **REFUTED** (430 `x` and 430 `t` NOUNSUP rows; `CRC FAILED: f2`) |
| D64-c | "Per member" Unsupported lines | `repro_mask.7z` | **REFUTED** (healthy members labelled) |
| D64-d | Plain 1/2/3/4/8-byte IDs and the near-miss, `x` and `t`, both builds | `a1.py` | survived (0 of 144) |
| D64-e | CRC-tail-on-DATA waiver on plain data errors | measured | survived, with the scope limit above |
| D64-f | comp 960, dict 8232, thr, props sweep, patch 512, pristine 130, grids | rerun | survived, 0 bad |

**Fix hint:** make the gate treat `MissingCoder("BCJ family")` for IDs that are not one of the six real 4-byte BCJ IDs, or any `03 03 ..` with length other than 4, as `UnsupportedMethod`. Also stop attributing the refusal to every member on `t`.

**Verdict: BROKEN.** Classes: `03 03`-prefixed unknown IDs reproduce the CRC-FAILED / `written 00000000` symptom, and the unknown-ID plus other-failing-folder compound loses the Unsupported class. Separately, valid 7zz BCJ2 archives are false-rejected.

That notification is only the background wait-loop I started, and it was killed. I killed the `fork`, `band`, `wide` and `tail` replays myself, and the wait-loop was stopped with them. It isn't a result and it doesn't change the report.

The `fork`, `tail` and `wide` replays were partial when I stopped them. They had 0 divergent among the 32, 9 and 2 `DONE` lines that had finished. `band` finished none, so I have no result for it. That is a gap in the standing-surface coverage. The verdict doesn't depend on it, because the two broken classes were reproduced directly.

The verdict stays **BROKEN**:
- Unknown IDs starting `03 03` still produce `CRC FAILED … written 00000000` where both 7zz builds say `Unsupported Method`.
- An unknown-ID folder after another failing folder loses the Unsupported class and can get a `CRC FAILED` line.
- Separately, 7zz-made BCJ2 archives are false-rejected.
