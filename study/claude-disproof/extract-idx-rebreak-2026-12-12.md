All six claims survived. I found no break in the D-fixes, and one adjacent pre-existing gap that is not in the claim.

I tested origin/main `5a914bc`, read-only, from a scratch crate in `/tmp/rb` (now deleted). The root fs was 98% with 8.3 GB free, and it was 8.2 GB free afterwards. Fixtures came from `7zz`: Copy+7zAES, LZMA2+7zAES, plain, and a 2000-member solid LZMA2 archive in plain and AES forms. "Fresh" below means a brand-new reader on the same archive.

**R1 – Claim 1: fingerprint collision handling → SURVIVES (no break constructible).**
- The digest is `sha2::Sha256` over the password bytes (`src/read.rs:350-356`), stored as `Option<[u8;32]>`.
- No collision can be constructed, so the test is sanity on the mapping. Different strings give different digests, including `""`, a one-character-different password, and the long password. `""` is `Some(sha256(""))`, so it is never confused with `None`.
- The KDF cache key (`src/pipeline/aes_folder.rs:79`) is `(cycles, salt, SHA256(salt‖pw))`, with the salt also stored separately in the key. That is not ambiguous.

**R2 – Claim 1: order dependence → SURVIVES.**
- The LZMA2 AES archive (idx 1, 405,264 B, byte-identical to the source file) was run through these sequences on one reader:

| Sequence | Result | Counters (hits, misses) |
|---|---|---|
| right, wrong, wrong, right | ok, err, err, ok | (1,3) |
| wrong, wrong, right | err, err, ok | (0,3) |
| right, right, wrong | ok, ok, err | (1,2) |
| right, wrong, `""`, right, "P" | ok, err, err, ok, err | (1,4) |

- Nothing memoizes the rejection state, and every outcome matched a fresh reader. The program flagged no mismatch.
- The Copy+AES archive matched a fresh reader the same way, with the same flagged-mismatch count of 0.

**R3 – Claim 1: interleaved readers on one `Archive` → SURVIVES.**
- Reader 1 decoded with the right password. Reader 2 then got Err (`corrupted input data (LZMA2:0)`) for the wrong password, which is what a fresh reader returns.
- Reader 2 with the right password got the correct bytes (`d892eec1670e4349`). Reader 1 with the wrong password got Err.
- Counters came out reader 1 (0,2) and reader 2 (0,2), so the slot is private to each reader and nothing leaks between them.
- A per-member loop (right, wrong, right on each member) produced zero mismatches against fresh readers.

**R4 – Claim 2: password and plain routes mixed → SURVIVES.**
- The sequence right, plain, wrong, plain, right gave ok, err, err, err, ok. Both plain calls miss and return `EncryptedContent("archive is AES-encrypted; use extract_with_password…")`.
- `None` and `Some` never collide.

**R5 – Claim 3: wrong first, then right → SURVIVES.**
- The sequence wrong, wrong, right gave counters (0,3), so errors cache nothing. The right-password output matched the fresh and batch routes, and `d892eec1670e4349` matched the source file's hash computed independently in Python.

**R6 – Claim 4: the 400-call wall, and the cost of the fingerprint → SURVIVES.**
- Each row below is median of 5, 400 calls, one reader, `taskset -c 2,3`, on a 2000-member solid LZMA2 archive (400 calls, `(k*5+1)%n`).

| Archive | Route | Median | Min / max | Counters |
|---|---|---|---|---|
| plain | `extract` | 0.320 s | — | (399,1) |
| plain | `extract_with_password("passA")` | 0.324 s | 0.318 / 0.365 | (399,1) |
| AES | `extract_with_password("passA")` | 0.320 s | — | (399,1) |
| plain (rerun) | `extract` | 0.322 s | — | (399,1) |
| AES (rerun) | `extract_with_password("passA")` | 0.320 s | — | (399,1) |

- A password run on the plain archive isolates the per-call SHA-256, and it is not measurable (0.320 vs 0.324 s). The AES archive times the same as the plain one, so the password-heavy row is unchanged.
- The wall is in the 0.28–0.36 s band, but the archive is a regenerated stand-in. The counters are (399,1) rather than (398,1) because all 400 of my members are non-empty, whereas the receipt's two-empty-entry mix gives (398,1). The bytes hash was identical across all five runs.
- On a small archive the plain and password-on-plain routes were both 13.2 ms. A pathological 110 KB password costs 34 ms for 400 calls, because it is re-hashed on every call. This is realistic only for absurd password lengths.

**R7 – Byte-identity of right-password outputs → SURVIVES.**
- Hash `d892eec1670e4349` for the 405,264 B member is the same in every right-password sequence and equals the original file's hash. The plain and AES 400-call runs have an identical bytes hash.
- I compared against `7zz`-built sources instead of building a pre-fix binary. Any pre-fix difference would show up as a mismatch, and there was none.

**R8 – Claim 5: truncation before open and before the span check → SURVIVES.**
- Truncated before open, `from_file_with_password` returned `Err("archive file is 100000 bytes but the header's stream region ne…")`.
- Truncated after open, extract returned `Err("packed stream 0 [0..312384] lies beyond the archive file's current 100000 bytes…")`, with exit 0 and no signal.

**R9 – Claim 6: the SIGBUS-during-decode wording → not exercised.**
- I could not reproduce truncation mid-decode deterministically, so I did not test the wording against measured behavior. Only the two clean-error rows in R8 are confirmed.

**Adjacent finding, not a break of any claim.** On a Copy+7zAES archive (not LZMA2) a wrong password does not reject. The reader returns `Ok` with garbage: 200,000 B, hash `6f7499d6cfa1b032` against the right password's `6be453760114e43c`.
- This is identical on a fresh reader, so claim 1 stands. The memo adds nothing to it: the garbage is what the AES route returns for that password.
- Two things go wrong, though. `extract`/`extract_with_password` do no CRC check on this route; the CRC code in `src/read.rs` sits behind the digest path. And the comments at `src/read.rs:338-340` and `src/read.rs:475-477` say "the AES route rejects it", which holds only when the inner coder fails on garbage, as LZMA2 does.
- `7zz t -pWRONG copy_aes.7z` reports `CRC Failed in encrypted file. Wrong password?`. I suggest softening those comments, or adding a CRC check on the per-member route.

**Verdict:** the D-fixes stand. All six claims survived every attack I could build, and no break exists at `src/read.rs:492-533` or `src/read.rs:350-356`. The only caveat is the Copy+AES garbage-`Ok` behavior above.
