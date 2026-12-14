# Round-22 re-break: BROKEN (four classes, plus ancillary finds)

The standing rows hold. The B1–B4 closure claims do not, because each class has a surface the round-22 gates never covered. I changed nothing in the repo. Nothing in the repo or siblings was modified; my work is in `/tmp/r22x`, `/tmp/r22adv`, and one new `zfleet` receipt.

## Setup and standing rows

- `/tmp/p19-lane` does not exist. I built 66e3f8d fresh (`/tmp/r22adv`, `CARGO_TARGET_DIR`; siblings include lazippier 55c053f).
- `cmp /tmp/r22adv/target/release/7zippy ~/…/7zippy-disproof/target/release/7zippy` printed `IDENTICAL`. So the binary the harness scripts drive is the 66e3f8d build.
- Harness caveat: the row scripts hard-code the disproof binary (`/tmp/e19/lib.py:2`). `ZFLEET_LANE` only changes which tree gets built and which HEAD sha is stamped. A receipt's `build` field is therefore not bound to the binary the scripts exercise.
- `zfleet probe --help` does not parse `--help`. It started a full probe against the shared disproof lane. I killed it.
- The full harness run is receipt `/tmp/fleet-tools/DL/zfleet-DL-66e3f8d-1797251458.jsonl`, digest `ca168ea45a8d479a`:
  - pristine130, exh_lzma, exh_lzma2, exh_delta, patch512, comp16, props300 and fork all returned counts `[0]`.
  - a4_compound returned counts `[23,3,3,1760]`, so 1760 is unchanged.
  - The standing rows are green. They also don't reach the surfaces below.

## N1: LZMA2 truncated uncompressed chunk (breaks B1 and B4)

**Claim broken:** B1 says wrong-password lands at both 7zz builds. B4 says deliver-then-refuse matches 7zz.

**Cause:** an uncompressed chunk (control `01`/`02`) declares more bytes than the pack has left. 7zz writes the bytes that are there, then reports a data error. Ours writes nothing from that chunk and fails with `truncated LZMA2 stream`.

**Plain repro, no AES.** The command was `python3 -I mk.py 01 3120 t1.7z`, which patches the pack stream's first chunk to `01 0c 30` plus random bytes:
- 7zz 23.01 and 25.01: rc 2, DATA, `f1.bin` 3120 bytes delivered.
- Ours: rc 1, `truncated LZMA2 stream`, nothing delivered.
- File: `/tmp/r22x/t1.7z`.

**Mid-stream** (`l2c.py`): a 100-byte chunk followed by a truncated `02 0f ff` chunk. 7zz delivers 3117 bytes. Ours delivers 100.

**Ordinary wrong password, flag-less cyc-19 archive:**
- Command: `python3 -I pwsweep.py aes3/aes.7z 150`.
- Result: 149 of 150 match; `wrong29` diverges. 7zz (both builds) delivers `f1.bin` 3122 bytes and ours delivers nothing.
- Cause: the garbage decrypts to `01 1e 90…`, which is an uncompressed chunk of 7825 bytes against about 3100 available.

**AES forge grid:**
- Command: `python3 -I aes3.py 11 30`. It uses the a2 families plus the 0x3f edge, 2400 rows, seed 11.
- Result: 8 file-set divergences, where both 7zz builds agree with each other and ours differs.
- Example rows: b0=`0x53`, `0x8b`, `0xbf` (the 0x3f carve) and `0xc0`/`0xcb`/`0xff` (the 0xc0 flag band).
- The re-run of the author's own `a2.py` against 66e3f8d gives `n 2096 div 3`, and `/tmp/e21/a2_r22d.out` ends at `div 2`. Both are the same shape: 7zz delivers `f1.bin` 3126, ours delivers `[]`. The claim does not mention these rows.

## N2: BCJ2 last byte of a branch or rc stream is accepted silently (breaks B3, "0 rc-divergence")

**Claim broken:** B3 says b1c shows 0 rc-divergence and the BCJ2 patch-table trailing branch matches 7zz.

**Cause:** flipping the final byte of the s2 (jump) or s3 (range-coder) pack stream of a BCJ2 folder. 7zz fails the folder. Ours extracts it with rc 0.

**Generator:** `/tmp/r22x/b3.py`, seeds 1001 and 2002, new content. Every pack stream was swept at offsets 0–9, the last 6 bytes, and 4 random offsets, with XOR 0x02/0x10/0x44/0xff.
- A (LZMA2 main), solid: 0 bad of 320.
- A (LZMA2 main), nosolid: 16 bad of 1020, at the last byte of streams 2, 3, 7 and 11.
- B (LZMA main), solid: 4 bad of 312.
- B (LZMA main), nosolid: 20 bad of 1048.
- All 40 bad rows are at `ps-1` of a stream, rc-only (ours rc 0 against 7zz rc 2). Offsets 0–9, including the first-bytes-of-branch sweep, are clean. That part of the claim holds.

**Repros** (`/tmp/r22x/b3_s3rc.7z`, `b3_s2jump.7z`):
- 7zz: rc 2, `ERROR: Data Error : #0`.
- Ours: rc 0, `Extracted 4 file(s).`

Plain LZMA, LZMA2 and bzip2 last-byte flips match (`lastbyte.py`, 12 rows each, 0 bad). The gap is specific to the BCJ2 sub-streams.

## N3: LZMA2 0xE1/0xE2 over-delivers (breaks B4's "0xE1+ deliver-then-refuse where 7zz does")

**Generator:** `/tmp/r22x/b4.py`. It uses 9 chunks across 3 files, swaps each chunk's control byte for 0xE1–0xFF plus controls, and sweeps chunks 4–8 again with E1/E2/E3/E8/FF/C1/A1.

**Result:**
- Solid, chunk 4 (E0→E1 and E0→E2): 7zz delivers `[150000, 46608]` and ours delivers `[150000, 90000]`.
- The row is rc-equal (both fail with DATA).
- Ours emits 43,392 more bytes than 7zz. Those bytes are byte-identical to the source file: `cmp -l src/t.txt <ours>` printed 0 differences. They are extra rows that 7zz never writes.
- Repro: `/tmp/r22x/n4_e1.7z`.
- Ours' error is `chunk's packed bytes exhausted before its declared output`. It is raised after the member is already written in full.

E3 and above, and all nosolid rows, match. The divergence sits at the edge where the declared output meets the window.

The same sweep also shows N1's partial-delivery gap, once more: solid chunk 7 (E0→01/02) delivers 87733 from 7zz against 87680 from ours.

## N4: B2 filter-slot forge in 3-coder chains (breaks B2 "no garbage members")

**Generator:** `/tmp/r22x/c1n.py`, a fresh chain family: arm/ppc/sparc/ia64/delta1/swap2/bcj+delta+lzma, nosolid and solid, 796 rows.

**Result:** 2-coder chains show no rc or file divergence. The only file-set differences there are the no-password AES rows below.

**Divergences:**
- `bcj_delta_lzma`, a 3-coder chain (BCJ → Delta:2 → LZMA), middle slot 1 forged to deflate with no props:
  - 7zz delivers a 1-byte member.
  - Ours delivers none.
  - Nine rows show the same pattern: `solid slot 1 deflate noprops` has 7zz `[1]` and ours `[]`; `nosolid slot 1 deflate noprops` has 7zz `[1,7300,6800]` and ours `[7300,6800]`.
- A filter slot forged to AES, with no password given: 7zz delivers nothing from the whole nosolid archive, and ours continues and extracts the other folders.
  - Example: `arm_l2 nosolid slot 0 aes keep`, 7zz `[]` against ours `[7300, 6800]`.
  - This one is plausibly an intentional difference. Ours doesn't abort on a missing-password prompt.

## Ancillary, outside the four classes

These came from the `lastbyte.py` sweep:
- **Hang.** Flipping the last byte of a deflate stream makes ours spin, with no output. `timeout 20 7zippy x -o. /tmp/r22x/df_flip.7z` gave rc 124, while 7zz returns `Data Error` immediately. Five of 12 deflate flips timed out at the 60 s harness limit. I did not check whether it predates round 22.
- **PPMd.** Last-byte flips are accepted silently (ours rc 0, 7zz DATA). That is 3 of 12 rows.
- **ARM64.** `unsupported method [10]`, matching the gap STATUS.md already lists. That is not a break.

## Boundary check

| Boundary named in the brief | Result |
|---|---|
| AES flag-set vs flag-less 0x3f edge | Fresh grid rows `0xbf`/`0xff`/`0x3f` diverge on file set only through N1. Header-encrypted forge (`he.py`, 384 rows): rc and files equal on all 384, wording-only class differences. |
| BCJ2 patch-table trailing branch | Broken (N2). |
| LZMA2 declared output vs streamed window | Broken (N3). |
| Sub-stream rejection at the clip | Broken at the end of the clip (N1, N2). |

## Verdict: BROKEN

B1, B2, B3 and B4 are each reopened by a row the standing battery doesn't cover. The gates they passed (b1c, a2, m2-6500) all sit on surfaces that avoid these edges. N1 is the most serious because it hits an ordinary wrong password at about 0.7% of passwords on a flag-less archive. The standing rows (a4_compound 1760 included) stay green.
