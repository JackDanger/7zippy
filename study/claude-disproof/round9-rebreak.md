# Round-9 re-break: extract-idx CRC ladder

**Verdict: BROKEN.** B3, B1 and B2 are each only partly closed on merged main (85d2cfb, with `target/release/7zippy` rebuilt at 21:53). I found no false positives, meaning no archive that ours rejects and 7zz accepts. All probe files are in `/tmp/hunt` and `/tmp/hunt/r9`, and I changed nothing in the repo.

Method: `sweep.py` and a parallel `/tmp/hunt/r9/sw2.py`, XOR 0x55 single-byte flips. Each flip runs `7zippy x` and `7zz x` and compares rc (zero vs nonzero) plus the extracted file names, sizes and md5. 7zz 23.01 is the oracle. I re-ran the key cases against 7zz 25.01 (`/home/termag/termag/projects/7zippy/vendor/bin/7zz`) and it gives the same result, so the oracle isn't the variable.

One caveat on my own tooling. The `t` comparison inside both sweep scripts is invalid, because it passes `-o` to `7zippy t`, which refuses it with rc=1. I verified every `t` claim below by hand without `-o`.

## What closed

| Claim | Result |
|---|---|
| B3 at `s1` flip 29795 (`d2.7z`) | ours rc=1, `m5.bin` 19999 bytes, matching 7zz. |
| B1 at `r7_l2aes` flip 35480 (`g1.7z`) | ours `f2.bin` 19603 bytes, matching 7zz (`./run.sh g1.7z r7pw`). |
| B2 at `s1` flip 29712 (`d1.7z`) | ours `m5.bin` 19978 bytes, matching 7zz. |
| `-f IDX` on intact members | indexes 0–3 on `g1.7z` and indexes 0–4 on `d1.7z` agree with 7zz. |
| False positives | none in any sweep. Over about 1,400 flips I never saw ours fail where 7zz succeeded. Clean archives with eos, odd lc/lp/pb, `c=64k` and tiny 0–65537 byte inputs all pass in both. |

## What is still broken

**B2 is not closed on the s2 family.** `./run.sh /tmp/hunt/f1.7z` (s2 flipped at offset 196069, the original round-8 repro) is unchanged:
- ours `src2/b4.bin` 160327 bytes, with `DIFFBYTES` against 7zz's 160241. The first 160241 bytes are identical (`cmp -n 160241`).
- Ours aborts with `coder error: LZMA2 backend error: corrupted LZMA2 chunk: range coder did not consume the whole chunk`. 7zz prints `Data Error : src2/b4.bin` and then lists errors for b5 and b6 as well.
- Sweep `sweep.py s2.7z - 195000 197000 7` gave 22 divergent offsets. 7zz stops at 160241 every time, while ours delivers 160243 to 160467.
- The s2a grid (`sweep.py s2a.7z PW 100 250500 997`) diverged at offset 196509. The stride-997 sweep of unencrypted s2 found none.
- On the s1 grid (`sweep.py s1.7z - 29200 29830 3`), offsets 29695 and 29770 diverge: ours 19968 vs 7zz 19961, and ours 19992 vs 7zz 19991. The same two rows appear on s3n3.
- On forged archives from `7zz a -ms=on -m0=lzma2` (114 offsets each), the last member is off by 1–9 bytes at the tail. The row counts are small (1–2 per archive) but nonzero.

| Archive | Offset | Member | Ours (bytes) | 7zz (bytes) |
|---|---|---|---|---|
| a1 (d64k) | 728573 | p5 | 5000 | 4997 |
| a4 (multi-block) | 736441 | p5 | 5000 | 4999 |
| a7 (d4m) | 638571 | p4 | 518577 | 518568 |

**B1 is not closed across the swept grid.**
- `sweep.py r7_l2aes.7z r7pw 32 36937 61` diverged at 36510. Ours `f2.bin` is 20031 bytes with md5 `2b25ca77`. 7zz's is 20030 bytes with md5 `17c1add1`.
- Forged archive b1 (`-ms=on -m0=lzma2:d=256k -ppw -mhe=on`) diverges at offsets 519199 (p4: ours 79305 vs 7zz 79294), 735733 and 735740 (p5: ours 5000 vs 7zz 4998).

**B3 is not closed.** The decoder still accepts some end-of-stream corruption with rc=0. These are false negatives, with 7zz at rc=2 and `ERROR: Data Error : #0`.
- `s1.7z` flipped at 29797 (`r9_a1.7z`): `7zippy x` and `7zippy t` both return rc=0 ("Everything is Ok (6 file(s))") and extract `m5.bin` at 20000 bytes, byte-identical to the original. 7zz returns rc=2 on both, with `m5.bin` also 20000 bytes. Both 7zz versions agree.
- The same 29797 flip on digest-less `s3n3.7z` is also accepted by ours.
- LZMA1 has the same class. A flip at 646393 or 646394 of `r9/a6.7z` (`-m0=lzma:d=1m`, solid) gives ours rc=0 and "Extracted 7 file(s)" against 7zz rc=2. `7zippy t` is also rc=0. 7zz 25.01 agrees with 23.01.
- 29797 is the second-to-last pack byte, so the final range-coder check still misses a late-code corruption.

## Beyond the claim: shape divergences

**Non-streamed failing runs deliver nothing where 7zz delivers the prefix files.**
- LZMA1 solid (`a6.7z`, 114 offsets): 104 divergences, all of this kind. Example: flip at 50663 leaves `p0.bin` (70000 bytes) and `p1.bin` undelivered by ours, while 7zz delivers `p0.bin` in full and `p1.bin` at 139283 bytes.
- AES + BCJ + LZMA2 chain (`b2.7z`, 107 offsets): 107 of 107 rows diverge. Example: flip at 339595 leaves ours with no `p0`, `p1` or `p2`; 7zz delivers `p0` (70000 bytes) and `p1` (300000 bytes), plus 929473 bytes of `p2`.
- AES + LZMA1 (`b3.7z`): 105 of 107 rows diverge, with the same pattern.
- These are outside the literal B1/B2/B3 claims, but they are failing-run delivered-shape divergences on AES-interplay chains the round-8 report listed as not probed.
- Clean AES variants did not diverge: AES+copy (`b4`), per-file AES folders (`b5`), and AES+LZMA2 with plaintext headers (`b6`, including a dense scan of its last 40 pack bytes).

**`x -f IDX` writes nothing on a failing member.** The `-f` switch sends exactly one member through the library's `extract(idx)` and writes it only on success. 7zz's per-member extract writes the delivered prefix.

| Archive | Index | Ours | 7zz |
|---|---|---|---|
| `d1.7z` | 5 | rc=1, no file | rc=2, `m5.bin` 19978 bytes |
| `d2.7z` | 5 | rc=1, no file | rc=2, `m5.bin` 19999 bytes |
| `f1.7z` | 4 | rc=1, no file | rc=2, `b4.bin` 160241 bytes |
| `g1.7z` | 4 | rc=1, no file | rc=2, `f2.bin` 19603 bytes |

Consequences:
- On `r9_a1.7z`, `-f 5` returns rc=0 and writes `m5.bin`, while 7zz returns rc=2 (the same B3 gap).
- For members after the failure (`f1.7z` indexes 5 and 6), both tools return nonzero and write no file, which matches.
- A follow-up on this: `-f 5` on `d1.7z` shows the real `x` run (19978 bytes) and the `-f` run (nothing) disagree on the same bytes. That is a flat-vs-streamed mismatch, one of the not-probed classes from round-8.

## Not probed
- Real bcrypt chains. 7z has no bcrypt mode, and the nearest AES variants I ran were the b1–b6 archives above.
- Forged archives whose size or dict header is rewritten to land the window in a specific place.

**Verdict: BROKEN**: B3-tail (second-to-last-byte flip accepted at rc=0, LZMA2 and LZMA1), B2-s2 (`f1.7z`, the s2 grid and the last-member tail rows), B1-aes (`r7_l2aes` 36510; b1 519199 and 735740). The LZMA1 and AES-chain shape divergences and `-f IDX` writing no prefix are additional gaps outside the literal B1/B2/B3 claims.
