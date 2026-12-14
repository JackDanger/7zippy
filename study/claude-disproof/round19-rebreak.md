# Round-19 re-break (sixteenth pass): BROKEN

I found 8 divergence classes against 7zz. The B2 and B3 closure claims don't hold. The B1 BCJ2 write path held. 7zz 23.01 and 25.01 agree on every row I ran, so the spec is unambiguous, and ours has to match it.

I tested merged head `a1c3492` at `target/release/7zippy`. My generators are new (`/tmp/e19/{lib,props,aes,aes3,chain,exh,bcj2s,flips}.py`). Repro archives are `/tmp/e19/repro_*.7z`, and raw outputs are `/tmp/e19/*.out`.

## 7zz 23.01 vs 25.01
- **Rows run:** props band 2834, AES sweep 4805, chain-ID forge 998, exhaustive LZMA/LZMA2/Delta/PPMd value sweeps 1124, BCJ2 forge/flip 306, flip sweep 630.
- **Result:** in all of them, 23 and 25 returned identical (rc, class, file set and sizes). No row is ambiguous.
- **Rule for AES props** (both builds):
  - `salt = ((b0>>7)&1) + (b1>>4)` and `iv = ((b0>>6)&1) + (b1&15)`.
  - Length must equal `2+salt+iv`.
  - If `b0&0xC0==0`, length must be 1.
  - Cycles above 24 are Unsupported.
  - Anything that parses derives a wrong key and reports "Data Error in encrypted file. Wrong password?".

## Broken classes

### B2 family (props band)

**1. AES single-flag props.** Ours accepts the wrong length set.
- Command: `python3 /tmp/e19/aes3.py`.
- Observed: for `b0=0x40, b1=0x10`, 7zz accepts only length 4 and ours accepts only length 3.
  - Same pattern for `0x40/0x11` (7zz 5, ours 4), `0x80/0x01`, `0x41/…` and `0x98/…`.
  - Ours counts a flag bit only when the other nibble is zero.
- Sweep: `python3 /tmp/e19/aes.py` ran 4805 cases and 780 diverged.
  - 572 are 7zz Unsupported vs ours Wrong-password.
  - 208 are 7zz Wrong-password vs ours Unsupported.
- Why it matters: the `lsb` blob `80 a5 …` is spec-valid at 18 bytes. 7zz gives Data Error/Wrong password and ours gives "unsupported method [6,241,7,1]". That's a verdict-class divergence.

**2. AES empty or absent props.** The wording depends on the neighbouring coder.
- On LZMA2+AES, ours matches 7zz.
- On LZMA, PPMd, BZip2, Deflate, Delta and BCJ + AES, ours says "invalid AES properties length 0 (expected at least 2 bytes)". 7zz says "Data Error in encrypted file. Wrong password?".
- On Copy+AES with empty props, 7zz writes `a.txt` (25990 B) and reports CRC Failed on that member. Ours says "coder 'AES+SHA-256' is recognised but not enabled (compile with the matching feature flag)" and drops `a.txt`.
- Source: `/tmp/e19/props_all.out`.

**3. PPMd, "value half" not closed.** Three sub-gaps.
- **Oversized props accepted by 7zz.** 7zz accepts props longer than 5 bytes. With `060000080000` it extracts 4 files, rc 0, on both builds. Ours says "unsupported method [3,4,1] (PPMd)".
  - Repro: `/tmp/e19/repro_ppmd_*` (`o2` is only the order-2 partial-output case below).
  - Hit every PPMd base (`long+1/+8/len21`).
- **Value-invalid props use the wrong class.** For order 0 or 1, mem below 2^11 (2048), mem 0xFFFFFFFF, and `00*n`, 7zz says "Unsupported Method : member". Ours says "coder error: PPMd backend error: Wrong PPMd parameter". That's 25 of 324 rows in `/tmp/e19/exh_ppmd.out`.
- **Partial-output size differs for wrong-but-legal orders or mem.** 75 rows differ. For example `o=2`: 7zz writes `a.txt` at 9270 B and ours at 4539 B.
  - Orders 4, 8–11 and 15 give ours 0 files where 7zz delivers 96–3997 B.
  - This is a smaller residual than the other two.

### B3 and R8 family (partial delivery, garbage writes, drops)

**4. BCJ2 corrupt or forged streams.** 147 of 306 cases diverge (`/tmp/e19/bcj2s.out`).
- Solid, byte flip in the BCJ2 call stream (s1), repro `repro_bcj2_flip_s1.7z`:
  - 7zz writes `a.txt` 25990, `b.bin` 2500, `c.x86` 1612.
  - Ours writes `a.txt` 25990, `b.bin` **28490**, `c.x86` **30102**.
  - Members overrun their declared sizes, and the first 2500 bytes of `b.bin` match.
- Solid, flip in the jump stream (s2) or the rc stream (s3): 7zz delivers all three members (rc 2). Ours writes nothing.
- Solid, flip in the main stream (s0): 7zz delivers partial members. Ours writes nothing.
- Non-solid: ours drops the first folder's member.
- Forged LZMA sub-coder props or IDs inside BCJ2, for example solid ci1 `rnd`:
  - 7zz gives `[25990, 2500, 55]`.
  - Ours gives `[0]`.

**5. Filter slot replaced by a non-LZ decoder, plus a Copy forge.**
- **Garbage member write.** `sparc+lzma` with the SPARC filter id swapped to bzip2, deflate or deflate64:
  - 7zz writes nothing.
  - Ours writes full-size `a.txt` 25990, `b.bin` 2500 and `c.x86` 2700 (the LZMA-stage output), then exits rc 1.
  - 12 of the 20 FILES rows in `chain_all.out` (the other 8 are Copy-forge rows).
- **Member drop.** A single-coder LZMA2, BZip2 or PPMd folder with the coder id forged to Copy and empty props, where pack size is less than unpack size:
  - 7zz writes a 3474 B prefix of `a.txt` and reports Data Error.
  - Ours refuses with "truncated input: Copy coder: packed size 3474 != unpacked size 31190" and writes nothing.
  - Repro: `repro_l2_copy_emptyprops.7z`.

**6. LZMA2 first control byte 0xE1–0xFF, accepted.**
- Repro: `repro_lzma2_ctrl_flip.7z` (0xE0 flipped to 0xE1).
- 7zz gives Data Error, rc 2. Ours gives "Everything is Ok (4 file(s))", rc 0, on both `x` and `t`.
- 31 of 255 control-byte values show it. The older build at `7zippy/target/release` does the same, so it isn't a round-19 regression.

**7. Non-LZMA single coders with a corrupt packed byte.** 7zz writes a partial member and ours writes none.
- 74 of 630 flip cases (`flips.out`): 36 BZip2, 28 PPMd, 10 Deflate.
- Probably known residual territory, but it contradicts "NO member drops".

### Decode gap, outside the round-19 claims

**8. A pristine 7zz AES+BCJ2 archive fails to extract.**
- Create it with `7zz a -mf=BCJ2 -ppw [-mhe=off|on]`. The correct password gives "range decoder first byte is not zero" and CRC failed.
- Repro: `repro_aes_bcj2_pristine.7z`. Ours rc 1, 7zz 23 and 25 rc 0.
- It also fails on older binaries, so it was already broken.

## Survived

| Check | Command | Result |
|---|---|---|
| LZMA props byte 0–255, plus 32 dict-bit values | `exh.py lzma` | 288 cases, 0 flagged |
| LZMA2 props byte 0–255 | `exh.py lzma2` | 256 cases, 0 flagged |
| Delta props byte 0–255 | `exh.py delta` | 256 cases, 0 flagged |
| Props blobs × eos × solid × encryption, across 11 coder bases (excluding AES, PPMd, ARM64) | `props.py` | no new classes beyond 1–3 |
| B1 BCJ2 write, fresh seeds, both 7zz builds | `sweep.py 7101` | 1220 jobs, 0 bad |
| B1 BCJ2 write, relat edges | `relat.py` | 127 jobs, 0 bad |
| B1 BCJ2 write, large sizes | `big.py` | 160 jobs, 0 bad |
| K1 unknown-ID | `e16/a1.py` against HEAD | 144 cases, 0 bad |

The B1 write family holds. I rebuilt `wr` against this tree (`/tmp/e19/wr`).

## Standing-surface replays (partial)

- **K2 compound states:** the verbatim `/tmp/e17/a4.py` (2894 cases) flags 1760.
  - Every flag is WORD or CRCTAIL (extra "CRC FAILED" lines, or only the first error class named), with 0 RC and 0 FILES divergences.
  - The unmodified e17 script run against the older `sevz` binary gives the same 1760, so the harness compare wasn't changed by my path edits.
  - I can't tell how you counted 0 bad, so I'm reporting this as a wording residual rather than a break.
- **Pristine 130 and the 8232 dict-forged set:** I didn't find the scripts, so I didn't run them. `pristine130.out` and `fork.out` are your own outputs and I didn't re-derive them.
  - The fork-lane and dict-forged DL rows are therefore not independently checked.

## Caveats

- My scratch used `/tmp/e19/w` for generated archives and extraction dirs. That is the same directory your `ctl.py` and `g19.py` use. Same-named files such as `c.7z`, `x.7z` and `lzma_enc.7z` may have been overwritten, so re-generate before trusting old `/tmp/e19/w/*.7z`.
- I changed nothing in the repository.
