**Re-break #4 on `MemberCrcFolds` (round-5 CRC scheme)**

I tested the tree at b9a92c3. `origin/main` (21db10b, PR #130) differs only in `scripts/tmux-msg.sh` and a study doc, so `src/` is identical. I made no repo writes. All attack archives, scripts and a library harness crate are in `/tmp/t4`, with its own target dir. 7zz is the oracle throughout.

**T1. Zero-length members in solid folders.**
- **Attack:** I crafted `[A|E|C]`, `[A|E|E|C]` and `[E|A|E]` (E empty, all digests defined). I flipped the first and last byte of the member before and after each E, 14 archives in all.
- **Result: SURVIVES.** `7zz t`, `7zippy t` and `7zippy x` agree on all 14, and the file sets are equal. For example, `z1_c1204` (flip in C's first byte) names `file 2`, which is m2, and 7zz says `CRC Failed : m2`. The empties exist and `t` reports `Ok` for them.
- **Command:** `/tmp/t4/run.sh a/z*.7z`

**T2. Digest-carrying members that start and end in the same first chunk.**
- **Attack:** An LZMA2 stored-chunk solid archive (random data, so a byte flip changes decoded bytes without a decode error) with members of 7, 9, 200000, 13, 70000 and 5 bytes plus two empties. a1 and a2 start and end inside the first chunk; a3's end, a4 and a5's start share a chunk. I flipped the first and last byte of every member, and one byte in the middle of a3.
- **Result: SURVIVES.** All 13 flips name exactly the flipped member. Each `CRC failed: file N` matches 7zz's `CRC Failed : d/aN`, so the boundaries are exact in both directions.
- **Decisive excerpt:**
  - Flip at a2's last byte: `file 3 … header bdd0e023, written a6d14558`.
  - Flip at a3's first byte: `file 4`.
  - Flip at a3's last byte: `file 4`.
- **Commands:** `flip.py b/l2.7z f/<n>.7z <off>`, then `7zippy t` and `7zippy x`.

**T3. Hasher reset and state carry.**
- **Audit:** There is no reset path to get wrong. `MemberCrcFolds::new` (`src/read.rs:1655`) builds one fresh `crc32fast::Hasher` per digest-carrying member. `feed` (`:1667`) clamps each fragment to `[offset, offset+size)`. `finish` consumes each hasher with `.take()`. No hasher is reused, so no state can leak.
- **Attack:** I patched exactly one member's digest in the end header (recomputing both header CRCs) on bzip2, LZMA2, LZMA2+AES and Copy solid archives, 24 archives with 6 members each. If state leaked, a neighbour would mis-fail.
- **Result: SURVIVES.** Every archive names only the patched member, in `t`, `x`, and 7zz. For example, `aeslp/b3` gives `file 3 … header a3749651, written a3749650`.
- **Command:** `patch.py` loop.

**T4. Partial digests and slot alignment (the S8 converse).**
- **Attack:** I tested multi-stream folders with no folder kCRC:
  - Digests for streams 0..1 of 3 (`p1`).
  - Digests for streams 1..2 of 3 (`p2`).
  - Digests for streams 2 of 3 (`p4`).
  - A folder kCRC plus `[T,F,F,T]` (`p3`).
  - An all-undefined declaration (`p5`).
  - Four mixed folders (`mf`): partial, then a single stream with folder CRC, then a full folder, then a single stream with a stored digest.
  - Eleven streams with the digest missing at stream 9 (`w`), so the bit-vector spans two bytes.
  - Two folders (3 and 8 streams) with 8 of 11 digests defined, one folder CRC'd (`v`).
  - A single-stream folder CRC with no SubStreamsInfo (`ns_c`).
  - I flipped the last and first byte of each member in turn.
- **Result: SURVIVES.** 37 crafted archives in `a2` plus 54 in `a`, 91 in all. Verdicts agree with 7zz and file sets match, with no over-cover or under-cover.
- **Decisive excerpts:**
  - `w_c9` (digest-less stream) is ok on both sides.
  - `v_c0` and `v_c7` fail on both sides, the digest-less-looking slots that the folder CRC covers via the translation.
  - `mf_c3221` names `file 2 … folder 1`, the folder-CRC-translated single stream.
- **Commands:** `run.sh a/*.7z`, `run.sh a2/*.7z`

**T5. Digest-less members never refuse, and the other members still cover.**
- **Result: SURVIVES.**
- **Decisive excerpts:**
  - `p1_c3221` and `p1_c3500` (digest-less C corrupted) are ok everywhere.
  - `p5_*`: with no digests at all, every flip is ok everywhere.
  - `p3_c1204` and `p3_c3221` (middle digest-less members corrupted) are ok.
  - `p3_c0` and `p3_c3834` still fail.

**T6. bzip2 route.**
- **Attack:** I corrupted compressed bytes at 4 offsets in a multi-block bz2 solid archive whose members span block boundaries (`b3`, `b5`).
- **Result: SURVIVES.** `t` and `x` always refuse, and the library routes (`extract_all` and `extract_all_parallel` at 1 and 4 threads) agree with 7zz on all of these archives. The error is bzip2's own class (`bzip2: invalid data`, not a fake Crc), and `t` flags the affected members. The 24 digest-patched archives in T3 cover per-member routing across blocks, including the multi-block members.
- **Result: BREAKS (minor divergence, not a data-integrity break).** On failure `x` leaves the member files unwritten that the failing decode had not reached, for example `files=0` at flip 200. 7zz behaves the same way, since a bzip2 decode error aborts the stream.

**T7. Library routes.**
- **Attack:** A harness crate calling `extract(i)` for every member, `extract_all`, and `extract_all_parallel` at 1 and 4 threads, with and without `7ZIPPY_BLOCK_DECODE=1`. I ran it on every archive above, with matching or wrong passwords where AES applies, and compared each result against `7zz t`.
- **Result: SURVIVES for C-A.** 128 plain archives agree with 7zz, plus all AES archives with `PW` and `WRONG`, and no route returned Ok where 7zz refuses. I got no false refusals on archives 7zz accepts.

**T8. Folder-granular `extract(idx)` over-refuses good siblings.**
- **Attack:** I corrupted one member of a solid folder and called `extract(i)` on every member.
- **Result: BREAKS C-C's "no false refusals" for the per-index route.** It over-refuses, so it fails closed rather than delivering bad bytes.
  - `p1_c1203` (only m0 corrupt): `extract(i)` errs `[0,1,2]`, so m1 and the digest-less m2 are refused.
  - `p2_c1204` (only m1 corrupt): errs `[0,1,2]`, so the intact, digest-less m0 is refused too.
  - `aesl_100000` (only a3 corrupt): errs `[2..7]`, so a1 is refused.
- **Mechanism:** `verify_substream_crcs(ms, folder_idx, &folder_out, password)?` at `src/read.rs:559` (also `:704`) gates the whole folder output before slicing the member. 7zz extracts the intact siblings.

**T9. Failing runs omit the empty-stream entries and, on one route, the bad member's file.**
- **Result: BREAKS C-E's "created AND counted" on failing archives.** On a successful archive the empties exist, and `r5_zero_len` passes with 4 files. On a failing archive:
  - 7zz creates `a0empty` and `a7empty`. 7zippy `x` creates neither, because `cmd_extract` returns with `return Err(err.to_string())` at `src/cli.rs:967-969`, before the empty/dir entry loop at `:984-1000`.
  - On the Copy+AES route with a corrupt member (`aesc_100000`), `x` also writes no file for the bad member. 7zz writes it. The LZMA2 streamed routes do write it.
- **Excerpt (7zz vs 7zippy file sets):** 7zz gets `a0empty a1 a2 a3 a4 a5 a6 a7empty`; ours gets `a1 a2 a4 a5 a6`.
- **Impact:** Disk-shape parity only. The rc is 1 and nothing corrupt is reported as Ok.

**T10. Wording and hints.**
- **LZMA2+AES with a wrong password: SURVIVES.** Inner-error class, `coder error: LZMA2 backend error: … must start with a dictionary reset`, with no Wrong-password hint and no fake Crc. This holds in the CLI (`t`, `x`) and in the library routes.
- **Plain corrupted LZMA2: SURVIVES.** `x` and the library give `LZMA2 backend error: range coder error: distance 287 exceeds available window`, with no hint. Stored-chunk plain corruption gives `CRC failed: file 4 (streamed decode of folder 0)`, with no hint.
- **No-password run on an AES archive: SURVIVES.** The error is `archive is AES-encrypted; use extract_with_password()`, with no hint.
- **Hint on corrupted data under the correct password: BREAKS (cosmetic).** Copy+AES and LZMA2+AES with a flipped stored byte under `-pPW` still print `… Wrong password?`. For example: `file 4 (streamed decode of folder 0, encrypted file) … Wrong password?`. This is the same wording class as 7zz's `CRC Failed in encrypted file. Wrong password?`, so it matches the oracle but not C-F as literally written.
- **Locus:** `MemberCrcFolds::finish`, `src/read.rs:1695-1700`, and `:2659`.

**T11. Test gates.**
- **Result: SURVIVES.** `cargo test --workspace --release` reports `306 passed; 0 failed; 2 ignored` (682 s), plus 1 doctest pass. All 73 matching `r5_*`, `folder_crc` and `copy_direct_plan` test lines are `ok`, including the four r5 fixture rows. I ran the full suite once rather than the filtered command alone.

Not covered: no med-of-5 timing rows (perf was out of scope for this slice), and a folder with zero sub-streams plus a folder CRC could not be built with `craft_round5_fixtures.py` (its crafter writes at least one stream per folder). Byte-gating the digest-translation edge for `n_sub == 0` (`header.rs:374`) is unattacked.

**Verdict:** The MemberCrcFolds scheme fails the stated "only if every row survives" condition because T8, T9 and T10's hint row break, though C-A (no corrupt bytes delivered as Ok), C-B and C-D survive and none of the three breaks delivers corrupt bytes. T8 breaks at `src/read.rs:559`/`:704` (the folder-wide gate refuses good siblings on `extract(idx)`). T9 breaks at `src/cli.rs:967-969` (early `return Err` skips the empty/dir entry loop and the bad member). The T10 hint row breaks at `src/read.rs:1699` and `:2659` (Wrong-password hint on correct-password corruption, matching 7zz's wording).

That notification is only the background wait loop I started being stopped at its time limit. It doesn't change the report. The full `cargo test --workspace --release` run had already finished with 306 passed and 0 failed, and I read those results directly from `/tmp/t7.log`, so I'm not restarting the loop.

The verdict stands: the MemberCrcFolds scheme doesn't meet the "every row survives" bar.

- **T8:** `extract(idx)` refuses intact sibling members, because the CRC gate at `src/read.rs:559` and `:704` covers the whole folder.
- **T9:** `x` on a failing archive skips the empty-stream entries, and on the Copy+AES route also the bad member's file. The early `return Err` at `src/cli.rs:967-969` causes it.
- **T10:** The "Wrong password?" hint also prints when the data is corrupted under the correct password. It matches 7zz's wording, but not C-F as you wrote it.

None of the three delivers corrupt bytes as Ok. C-A, C-B and C-D survived every attack I ran.

The attack archives and the harness crate are in `/tmp/t4`. I made no repo writes.
