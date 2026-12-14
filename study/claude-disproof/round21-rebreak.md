**Verdict: BROKEN.** I found four classes where ours differs from both 7zz builds. They are listed in the report below, with the standing N7 residual folded into the first of them. The closures that survived are listed too.

I tested HEAD `0c383ce` (release build). 7zz is 23.01 at `/usr/local/bin/7zz` and 25.x at `/home/termag/termag/projects/7zippy/vendor/bin/7zz`. All generators are fresh, in `/tmp/e21` (`a2.py`, `p1.py`, `b1c.py`, `c1.py`, `pr.py`). I changed nothing in the repo.

## Broken classes

**B1 — AES flags set, valid length, cycles 25..0x3e: N1 is not closed.**
- With b0 in `0x40/0x80/0xc0` plus cycles 25..62 and a props length that fits the salt/iv arithmetic, both 7zz builds return `Unsupported Method`. Ours returns the Wrong-password / Data Error class (`DATA,PW`).
- Command: `python3 -I /tmp/e21/a2.py`. It runs 2096 craft×password cases over the b0 grid (0x00/0x40/0x80/0xc0 × cycles 0..63) and the flag-less/short/bare extras.
- Result: `n 2096 div 913`.
  - 912 of the 913 rows are exactly this class: 3 flag sets × 38 cycles values × 4 (sz,iv) shapes × 2 passwords (correct and wrong), 7zz = UNSUP on both builds, ours = DATA,PW.
  - Example row: `b0=99 b1=00` (props `99 00 00`) with the correct password.
- Minimal repro: `/tmp/e21/repro_aes_flag_cycles25.7z`. 7zz 23.01 prints `ERROR: Unsupported Method : f1.bin`. Ours exits 1 with `coder error: Data Error in encrypted file. Wrong password?`.
- The flag-less cases `0x18/0x19/0x1a` all match 7zz, so only the flag-set arm is wrong. `repo src/pipeline/aes_folder.rs:194` has `AesProperties::parse(..).unwrap_or_else(default_aes_props)`. My guess, which I did not verify, is that parse fails for these shapes and the fallback swallows the cycles>24 check.
- The receipt's "80/80" table did not cover cycles 25..62 with flags set.
- Other rows that matched: flagged `0x3f` (b0 `0x7f/0xbf/0xff`) agrees with 7zz.
- One further row, `d8/ff` (wrong password): 7zz delivers a 3126-byte garbage prefix of `f1.bin`, ours delivers none. That is probably the known garbage-decode partial face.

**B2 — N4 is not closed for filter+LZMA chains with the filter slot forged.**
- With the filter slot (slot 1) forged to Deflate/Deflate64/BZip2, ours still writes full-size garbage members and exits with CRC failed. 7zz writes none.
- Repro: `/tmp/e21/repro_n4_delta3_slot_bzip2.7z` (the `-m0=delta:3 -m1=lzma` chain, slot 1 → bzip2, props stripped).
  - Both 7zz builds: rc 2 and an empty directory.
  - Ours: `CRC failed: file 0 ... header d7b51c5b, written 932ef7a8`, and `m1.bin` (20000 B) and `m2.bin` (6500 B) are written, both != source.
- Command: `python3 -I /tmp/e21/c1.py`. Result: `tot 468 bad 146`.
  - After removing word-only artifacts, 24 rows are "ours writes MORE than 7zz".
  - The LZMA2 chains (`arm_l2`, `bcj_l2`, `sparc_l2`) are clean.
  - The LZMA (not LZMA2) chains `delta3_lzma` and `ppc_lzma` still write members.
  - `ppc_lzma` nosolid with slot 1 → deflate writes `m1.bin` (20000 B, equal to the source because PPC was a no-op on that data) where 7zz writes none. Repro: `/tmp/e21/repro_n4_lzma_slot_deflate.7z`.
- The LZMA slot itself, forged, matches 7zz (slot 0 rows show no extra file).
- The remaining c1 rows are partly measurement artifacts, because ours' error wording does not match my `cls` regexes. The other known residual is the AES-forge rows. There, 7zz aborts with no files and ours still extracts the unaffected second folder (the standing "AES-prompt" residual).

**B3 — BCJ2 flip walk parity is not matched (N3/N6 "member table matches").**
- Command: `python3 -I /tmp/e21/b1c.py`. It builds a 4-stream BCJ2 archive from fresh x86-like data, solid and non-solid, and XORs 0x01/0x10/0x80/0xff at fresh random offsets in every pack stream.
- `solid`: 352 cases, 257 differ from 7zz (by stream: s0 81, s2 88, s3 88). `nosolid`: 756 cases, 559 differ. Both 7zz builds agree with each other.
- The divergences are two kinds:
  - **Under-delivery:** 7zz delivers a partial member with Data Error, ours delivers none (e.g. s0 off 1: 7zz delivers `[30000, 9000, 1244]`, ours `[]`).
  - **rc mismatch:** ours exits 0 where 7zz exits with Data Error, 22 rows. This is B4 below.
- The overrun half of N3 does hold. Matching by file name, 0 of 1108 flips deliver more bytes than 7zz. `28490/30102` is gone.
- The STATUS entry for round 21 already says N5/N6 "SURVIVED in-receipt" as the upstream lazy-rc-mixer carry. The brief says "CLOSED / member table matches", and that is not what I measured.

**B4 — N7 "acceptance parity" is false; ours silently succeeds.**
- Flipping the first LZMA2 control byte from `0xE0` to `0xE1` (solid BCJ2 archive, byte at offset 32; repro `/tmp/e21/repro_n7_e1.7z`) gives different results:
  - 7zz 23.01: rc 2, `ERROR: Data Error : #0`.
  - Ours: rc 0, `Extracted 3 file(s)`, content byte-equal to the source.
- The STATUS entry itself says "both builds Data/Error while ours accepts". That is non-parity: the first-chunk guard was reverted, not matched.
- The `r20_sweeps.py` header describes this class as "ours refuses post-guard". It no longer does.

## Survived

- **N2 PPMd ceiling.** `python3 -I /tmp/e21/p1.py`: 179 craft rows (orders 1,2,3,4,6,32,63,64,65,66,67,100,127,128,200,254,255, with mem values 0x800 to 0xffffffff including `0xffffffdb/dc/dd/de/fe/ff`, plus tails). Only 12 rows diverge from 7zz.
  - Every order ≥65 and mem ≥0xffffffdc row, including the 64/65 edge and the mem-limit edge, matches both builds as Unsupported.
  - The 12 divergences are all low-order or low-mem garbage-decode rows (orders 2–6 with mem 0x800/0x801, plus the o2 rows at larger mem). 7zz delivers a partial (e.g. 7292 B) plus Data Error, and ours delivers nothing or 557 B. That is the receipted C3/C7 PPMd partial-synthesis carry, not a gate defect.
- **Pristine spot-check.** `python3 -I /tmp/e21/pr.py` (15 method chains × 5 option sets, with and without AES and header encryption): `n 75 bad 10`.
  - All 10 bad rows are `-m0=arm64`, a documented declared gap (`unsupported method [10]`).
  - The other 70 are byte-equal.

## Not done

- I did not replay the K1 2208 set, the dict-forged 8232, the comp16 960, the fork lane or the 225-combo props sweep. Their generators were not in `/tmp/e20` or `/tmp/e19` (only output files), and I did not rebuild them, so the standing surfaces are unverified by me.
- I did not test the BCJ2 "trailing branch crosses the patch tables" boundary. The flip offsets I used were 0..5, the last two bytes, and 14 random positions per stream.

## D-rows

| Claim | Attack | Result |
|---|---|---|
| N1 closed | `a2.py`, 2096 cases | refuted (912 rows, B1) |
| N2 closed | `p1.py`, 179 rows | survived (12 residuals are the receipted partial carry) |
| N3 no overrun | `b1c.py` by-name overrun, 1108 flips | survived (0) |
| N3+N6 member table matches | same run | refuted (816 divergent rows, B3) |
| N4 no garbage members | `c1.py`, 468 forges | refuted for the LZMA-family filter slot (B2) |
| N7 acceptance parity | one byte flip | refuted (B4) |
