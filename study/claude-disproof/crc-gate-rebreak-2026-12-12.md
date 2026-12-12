The CRC-gate claim set does not stand. Three rows break it, and the other rows survive. The repo is untouched (`git status` clean). I tested HEAD `08a2adf` against the pre-gate commit `3fec2e3` as baseline. Scratch work is in `/tmp/rb2` (2.9 MB left, root fs still at 98%).

Rows:

- **Q1 (a, empty members) — SURVIVES.**
  - I tried an archive with an empty member at idx 0, and hand-crafted folders with a 0-byte sub-stream at the start and middle (`craft/mk.py`, v10 and v11).
  - Empty members return `Ok len=0` under any password, and never bump the memo counters: `sa idx0: W Ok len=0 counters=(0,0)`.
  - A corruption elsewhere in the folder is still caught: `v10_cC` gives `ERR CRC failed: sub-stream 2 of folder 0`, matching 7zz's `CRC Failed : v10_2.bin`.

- **Q2 (a, missing-CRC members) — SURVIVES.**
  - The gate skips a sub-stream whose CRC is `None`, at `read.rs:2446`.
  - `v6none` (no CRCs at all) and the uncovered members of `v1mixed` extract Ok, which is the same verdict as 7zz.

- **Q3 (c, mixed CRC'd and non-CRC'd streams in one folder) — SURVIVES, with a stricter-than-7zz note.**
  - `v1mixed` has three streams in one Copy folder and a CRC on stream 1 only.
  - Corrupting stream 1 gives `ERR CRC failed: sub-stream 1 of folder 0` on `extract(0)`, `extract(1)`, `extract(2)`, `extract_all` and the parallel route.
  - 7zz fails only `v1mixed_1.bin` and still delivers members 0 and 2. The gate is whole-folder, so one bad CRC'd stream also refuses its healthy neighbours. This is conservative, not unsafe.

- **Q4 (d, memo poisoning after a CRC-fail) — SURVIVES.**
  - `seq` on `copy_aes_200k.7z`: `R W W R R` gives `counters (0,1) → (0,2) → (0,3) → (1,3) → (2,3)`.
  - The wrong-password fill is rejected, nothing is cached, the next right-password call misses and refills correctly, and the call after that hits.
  - Order sequences `RWRWR` on Copy+AES, multi-folder Copy+AES and LZMA2+AES all behave identically to a fresh reader, for each idx.

- **Q5 (f, LZMA2+AES wording class) — SURVIVES.**
  - 300 distinct wrong passwords through the CLI gave 272 `LZMA2:0 stream must start with a dictionary reset`, 15 `LZMA2:4`, 5 `LZMA2:3` and 8 `truncated LZMA2 stream`.
  - I saw no Crc-class error, and no rc=0 in 400 `x` runs and 400 `t` runs.
  - 7zz's wording for the same archive is `Data Error in encrypted file. Wrong password?`, so the inner-error class lines up. For Copy+AES, 7zz says `CRC Failed in encrypted file. Wrong password?` and ours says `CRC failed: … (encrypted file) … Wrong password?`.

- **Q6 (b, `t` / `x` / `e` on a wrong password) — SURVIVES.**
  - On Copy+AES in single-folder, multi-folder and solid shapes, `x` and `e` refuse with the CRC class and write 0 files (`files=0`).
  - `t` is the same.
  - The refusal lands before any output is written.

- **Q7 (b, plain corrupted Copy on `x` / `e`) — BREAKS claim 2 on the CLI route.**
  - `7zippy x -o o v7allsub_cA.7z`, where stream 0 is corrupted and its CRC is in the header, prints `Extracted 3 file(s).` with rc=0.
  - `t` on the same file says `CRC FAILED: v7allsub_0.bin` with rc=1, and so does 7zz.
  - The library routes (`extract(idx)`, `extract_all`, `extract_all_parallel`) refuse correctly: `ERR CRC failed: sub-stream 0 of folder 0`.
  - The mechanism is the direct-copy plan at `read.rs:2395-2398`, where `plan.copy = password.is_none() && …`; that route never reaches the gate.
  - This sits inside the claim 6 streamed-CRC territory, so it is documented, but claim 2's "on the plain call either" is only true for the library call. The CLI `x` / `e` still extracts corrupted plain Copy members as Ok garbage.
  - The password case is safe, because a password sets `plan.copy` to false and the gate runs.

- **Q8 (a, c; folder-level CRC) — BREAKS claims 1 and 2 for this archive class.**
  - I crafted `v2folder1_cA.7z`: one Copy folder with one stream, the CRC stored in UnpackInfo (`folder.unpack_crc`), no SubStreamsInfo digest, and the payload byte-flipped.
  - 7zz: `ERROR: CRC Failed : v2folder1_0.bin`.
  - Ours: `t` prints `Ok: v2folder1_0.bin … Everything is Ok` (rc=0), `x` extracts it, and the library gives `idx0 Ok len=1000`, `extract_all` Ok, parallel Ok.
  - The mechanism is `verify_substream_crcs` at `read.rs:2446`, which reads only `ms.unpack_stream_crcs`. `folder.unpack_crc` is parsed at `container/header.rs:292` and never checked on any read route (`grep unpack_crc src/read.rs` returns nothing).
  - For a Copy+AES folder written this way, a wrong password would extract as Ok garbage.
  - I could not craft an AES version, and 7zz itself writes SubStreams CRCs for file data. So I demonstrated the class on plain Copy only; the AES case follows from the code, not from a run.

- **Q9 (a, c; folder CRC next to SubStreams digests) — BREAKS the parser, fail-closed.**
  - A spec-valid header with a folder CRC on a 1-stream folder plus SubStreams digests for the other folders (`v5two`, `v8`, `v9`) is rejected with `invalid header: unexpected property Name in SubStreamsInfo`, while 7zz says `Everything is Ok`.
  - The mechanism is `header.rs:369-372`, which reads digests for all `total_sub` streams. The spec skips streams whose CRC the folder already carries.
  - It is not a bypass, because the archive is refused. It is a compatibility gap, and it is why Q8's class could be fixed by gating `folder.unpack_crc` and fixing the digest count together.

- **Q10 (e, batch / collect route cost) — SURVIVES; extra CRC pass, no memo regression.**
  - I used a 48 MB Copy archive of 8 members, with `rb` as the new build and `rbold` as the pre-gate build, taskset 2,3, 5 runs each:

  | Route | New (ms) | Old (ms) | Difference |
  |---|---|---|---|
  | `extract_all`, plain Copy | 9.1 / 9.2 / 9.5 | 7.1 / 7.1 / 7.2 | +2.1 ms (+30%) |
  | `extract_all`, Copy+AES | 17.9 / 18.0 / 18.1 | 16.4 / 16.9 / 16.9 | +1.1 ms (+6%) |
  | parallel, plain Copy | 7.8 / 7.9 / 8.0 | 7.5 / 7.6 / 7.7 | +4% |

  - The gate's extra pass is real on batch routes, even for plain Copy. Claim 3's "only at fill time" holds for the memo path.
  - There is no CLI hits banner at HEAD. `grep hits src/cli.rs` finds nothing, and the counters are only exposed through `memo_counters()`. I could not check a banner that does not exist.

- **Q11 (claim 3, 400-call memo wall) — SURVIVES.**
  - `copy_aes_200k.7z` with the right password, 400 `extract_with_password` calls, taskset 3, 5 runs:

  | Build | Wall (ms) | Counters |
  |---|---|---|
  | New | 19.2 / 19.1 / 18.9 / 18.9 / 19.0 | (399, 1) |
  | Old | 19.0 / 19.1 / 19.1 / 20.1 / 18.9 | (399, 1) |

  - Hits are 399 and the new and old builds are indistinguishable. My harness has no 0.28–0.36 s row to compare against, so I verified the hit count and the new-versus-old equality, not those absolute figures.

**Verdict: the CRC-gate claim set stands ONLY if every row survives, and it does not, because Q7, Q8 and Q9 break it.**
- Q8 is the substantive break: `read.rs:2446` ignores `folder.unpack_crc` (parsed at `container/header.rs:292`), so folder-CRC-only archives extract as Ok garbage.
- Q7 is the CLI-only gap at `read.rs:2395` (plain Copy direct plan), where claim 2 is true only on the library calls.
- Q9 is the `header.rs:369` digest-count bug, which fails closed.
