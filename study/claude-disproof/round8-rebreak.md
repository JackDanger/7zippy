# Report: round-8 extract-idx CRC ladder, adversarial pass

**Verdict: BROKEN.** I found three classes where 7zippy and 7zz differ on failing round-8-shaped archives. Classes 1 and 2 are reproducible on small archives I built with `7zz a`. Class 3 reproduces on the committed AES fixture with one byte flipped. I changed nothing in the repo, and everything I built is in `/tmp/hunt`.

## Method
- Driver `/tmp/hunt/sweep.py` flips one byte (XOR 0x55) at many offsets of a pristine archive.
- For each flip it runs `7zippy x`, `7zippy t`, `7zz x -y` and `7zz t -y`. It compares rc (zero vs nonzero), then the list of extracted files with size and md5. A single-archive driver, `/tmp/hunt/run.sh`, prints the full logs.
- 7zz is 7-Zip 23.01 arm64, on PATH. I built the `7zippy` binary with `cargo build --release` on main at 8f39b42.
- I did not use the `extract(idx)` library path. The CLI has no per-idx switch, so the `extract(idx)` vs whole-run comparison is **not probed**.

## Breaking classes

**B1: AES+LZMA2 streamed `x` is not byte-identical to 7zz's failing run (W2/W3 claim).**
- Command: flip `corpora/fixtures/archives/r7_l2aes.7z` at offset 35480 (XOR 0x55), then `/tmp/hunt/run.sh /tmp/hunt/g1.7z r7pw`.
- Measured:
  - `7zippy x`: `./f2.bin 20060`, rc=1.
  - `7zz x`: `./f2.bin 19603`, rc=2.
  - `cmp -n 19603` on the two files shows the first 19603 bytes are identical, so ours writes 457 extra bytes.
- The sweep `sweep.py r7_l2aes.7z r7pw 32 36937 211` found this as 1 divergent offset in the swept set, at 35480. The test offset 36690 matches. So the claim holds only for the flip offsets the battery uses.
- The wording does match here. Both say `Data Error in encrypted file. Wrong password?`, and `t` flags only `f2.bin` in both.

**B2: plain LZMA2 failing `x` over-delivers the corrupt member, with sizes that differ from 7zz.**
- Archive `s1.7z` is `7zz a -mx5 -ms=on -m0=lzma2:d16k` over 6 text files, with two zero-length members. Flipping offset 29712 (`d1.7z`) gives:
  - `7zippy x`: `src/m5.bin 20000`, rc=1, message `CRC failed: file 5 (streamed decode of folder 0)`.
  - `7zz x`: `src/m5.bin 19978`, rc=2, message `ERROR: Data Error : src/m5.bin`.
  - The first 19978 bytes are identical (`cmp -n 19978`).
- The same sweep shows 15 more divergent offsets between 29300 and 29800 (step 5). Every one has ours at 20000 and 7zz at 19943–19999. Offset 29795 is the worst case; see B3.
- The larger archive `s2.7z` (`-mx1`, `d64k`, 7 members) shows it too. In `f1.7z` (offset 196069), member b4 is 160327 bytes in ours and 160241 in 7zz.
- In the stride-97 sweep of `s2.7z` (about 2,580 offsets):
  - offset 97905: b2 is 49177 in ours and 49176 in 7zz (off by 1);
  - offset 245539: b6 is 60900 in ours and 60771 in 7zz.
- The rest of the stride-97 sweep, 3 divergent offsets in total, are the same class.
- The encrypted-header archive `s2a.7z` (`-pPW -mhe=on`, stride 211) shows it as well:
  - offset 96459: b2 is 49295 in ours and 49176 in 7zz;
  - offset 146677: b4 is 59840 in ours and 59718 in 7zz;
  - offset 245636: b6 is 60800 in ours and 60771 in 7zz.
- In every case 7zz stops earlier. The `t` flag set and the `N of M` tail still match 7zz in the cases I diffed (`f1.7z`: 3 of 7 against 7zz's 3 sub-item errors).

**B3: end-of-stream corruption is accepted by ours with rc=0, where 7zz fails.**
- `s1.7z` flipped at offset 29795 (`d2.7z`, a pack-stream byte inside the last 4 bytes of the range coder's tail):
  - `7zippy x` and `7zippy t` both return rc=0. The extracted `m5.bin` is byte-identical to the original (`cmp` clean).
  - `7zz x` and `7zz t` return rc=2 with `ERROR: Data Error : src/m5.bin` and write 19999 bytes.
- The digest-less rotation shows the same thing. I built `s3n3.7z` with `/tmp/hunt/nocrc.py`, which patches the header so the last member has no digest. Flipping at 29757 gives ours rc=0 and `m5.bin` 20000 bytes, against 7zz's `m5.bin` 19984 bytes and rc=2.
- So the decoder's end-of-stream strictness differs from 7zz's. When the last member has no digest, nothing downstream catches it.

## Classes probed that matched 7zz (rc failure, file shape, tail line)
- **Zero-length members next to the corrupt member** (`dd`, `e0`, `b1`, `b3`) matched everywhere except in B1–B3.
- **A flip in member 0 or an early member.** The `s1` sweep at stride 53 had 0 divergences except in B2/B3. Strides 311 and 997 had none.
- **Two corrupt members in one folder.** A mid-folder flip kills every later member. `e1.7z` gave ours `2 of 4 file(s) failed` against 7zz's `Sub items Errors: 2`, and `f1.7z` gave `3 of 7` against `Errors: 3`.
- **A digest-less member in mid-run** (`s3n1`, `s3n0`, `s3n12`). A flip at 22000 gave `2 of 4` in ours and `Sub items Errors: 2` in 7zz. M in the tail counts all members, not only digested ones. Digest-less members print `Ok:` in ours, and 7zz prints nothing per member.
- **Wrong password on `r7_l2aes.7z`.** Ours refuses with `Data Error in encrypted file. Wrong password?`, rc=1. 7zz reports the same text for f0, f1 and f2 (`Sub items Errors: 3`), rc=2. Both extract zero files.
- **Large streamed folder** (`h1.7z`, 71 MB over 5 members, flipped at 30,000,000). `c3` is 19621608 bytes in both, and the `t` flags match (`c3`, `c4`). I do not know that this size forces the streamed window mid-fragment, so streamed vs flat is only lightly probed.
- **rc convention.** Ours returns 1 and 7zz returns 2 on every failing run. I treated that as pre-existing and compared zero vs nonzero only.

## Not probed
- `extract(idx)` vs `extract(0..N)`: no CLI path.
- Bcrypt/serialized-password chain variant.
- A deliberate chunk-boundary spanning member.
- A flat vs streamed comparison on identical corrupt bytes.

**BROKEN: B1 (AES+LZMA2 delivered-prefix not byte-identical to 7zz), B2 (plain LZMA2 delivered-prefix size differs from 7zz), B3 (tail-corrupt flip accepted with rc=0).**
