## Re-break #5: the extract-idx CRC ladder at 73c0946

Round-6 does **not** stand. F2, F4, F6 and F7 survive. F1, F3, F5 and F8 break, and F9 is a new break in the failing-`x` stdout. All the breaks come from three routes the earlier rounds never exercised:
- LZMA2 decoder-level corruption.
- A plain folder under `-p`.
- A preceding corrupt sibling.

**Setup.** HEAD f587012 has a tree identical to origin/main 73c0946. I ran `cargo build --release` in the repo, which only touched the gitignored `target/`. All other work is in `/tmp/f5` (about 25 MB; `df` shows 6.4 GB free):
- A path-dependency probe crate calls `Archive::reader().extract(idx)` and `extract_with_password`.
- `craftlib.py` is the committed `craft_round6_fixtures.py` `build()` with per-slot digest overrides (an int overrides the CRC value; `False` means no digest).
- `cmp.sh` runs `7zz x -o… arch name` per member and prints the `7zz` verdict next to `extract(i)`.

### Rows

**F1. A1, corrupt siblings never cause refusal. BREAKS, two ways.**

- **(a) Preceding corrupt sibling.** This is a parity break against `7zz`, in the rc and error text. With `d_TTF_c1.7z` (3 Copy members, all digests, m1 corrupt), `7zz x arch m2` prints `ERROR: CRC Failed : m1`, exits rc=2 and writes m2 correctly. Our `extract(2)` returns `OK 613 bytes`. `7zz` reports the corruption of members *before* the requested one in a solid folder. It stays silent about members after it (`[m0] rc=0 clean`).
  ```
  d_TTF_c1.7z [m2] 7zz rc=2 ERROR: CRC Failed : m1 wrote613 | ours: idx 2: OK 613 bytes
  d_TTF_c02.7z [m1] 7zz rc=2 ERROR: CRC Failed : m0 wrote2017 | ours: idx 1: OK 2017 bytes
  ```
  Ours is arguably the better semantics, but the claim and the doc comment at `src/read.rs:405-410` ("matching 7zz") overstate it. The slot-to-digest mapping is correct in every digest pattern I crafted (TTT, TTF, FTT, TFT, FFT, with one or two corrupt members). A member's own digest decides its own verdict. The cleaner of two corrupt members passes (`d_TTF_c02` idx 1 OK).

- **(b) Decoder-level corruption refuses intact members. This is the sharper break.** With `U_late.7z` (unencrypted solid LZMA2, damage only in f2's region), `extract(2)` and `extract(3)` fail on the intact f0 and f1:
  ```
  idx 2 f0.bin: ERR coder error: LZMA2 backend error: range coder error: distance 12616642 exceeds available window
  7zz t U_late.7z f0.bin -> "Everything is Ok"; 7zz x … f0.bin rc=0, sha1 215bbb68 == original
  ```
  The same happens with `L_late.7z` (LZMA2+AES): `pw w/L_late.7z PW g2 g3 g4` gives `coder error` for all three. The per-member gate at `read.rs:521` and `:560-580` only covers failures that CRC-mismatch. `decode_folder_route` at `read.rs:559` errors for the whole folder before any per-member slicing, so a corrupt sibling does cause refusal on this class.

**F2. A1, member with its own zero-length digest. SURVIVES.** I crafted streams `[A, b'', C]`.
- **Good CRC-0 digest** (`e_good`): `extract(1)` is OK with 0 bytes, matching `7zz` rc=0.
- **Wrong digest on the empty member** (`e_baddig`, `deadbeef`): `extract(1)` refuses with `header deadbeef, decoded 00000000`. `7zz` says `CRC Failed : m1`.
- **Same in last position** (`e_lastbad`): `7zz` and ours both refuse member 2.
- **No digest on the empty member** (`e_nodig`): clean on both.
- The only difference is the F1(a) rc quirk for members after a bad one.

**F3. A2, failing `x` disk shape on solid LZMA2 and LZMA2+AES. SURVIVES for CRC-class failures, BREAKS for coder-class failures.**
- **CRC-class survives.** `R_f0/R_f1` (plain) and `RA_f0/RA_f1` (+AES) are incompressible data, so only the CRC mismatches. Ours writes e0, f0, f1 and f2 at full size plus the dd directory, rc=1, with the wording `CRC failed: … (encrypted file) … Wrong password?`. That matches `7zz`'s file set and rc=2.
- **Coder-class breaks.** `U_{early,mid,late}` and `L_{early,mid,late,tail}` fail with `coder error: LZMA2 backend error…`. Ours writes only `dd/` and `e0`, and no data files at all. `7zz` writes the intact members plus the partial bad one.
  ```
  U_late 7zz: e0 0, f0.bin 19561, f1.bin 19558, f2.bin 19560 | ours: e0 0
  U_mid  7zz: f0.bin 19561, f1.bin 9871                       | ours: e0 0
  L_late 7zz: f0 19561, f1 19558, f2 18005 (rc=2, "Data Error in encrypted file. Wrong password? : f2.bin") | ours: e0 only
  ```
  The CRC-class wording also differs on `L_tail`: `7zz` says `CRC Failed in encrypted file. Wrong password?`, ours says `coder error`. The claim that LZMA2 streamed routes write the bad member's file holds only when the decoder survives to the digest.

**F4. A2, parallel failing routes. SURVIVES.**
- Four concurrent `7zippy x -o SAMEDIR R_f1.7z`, three rounds: every round gives rc `1 1 1 1`, with e0/f0/f1/f2 all 30000 B and no conflict.
- Four concurrent `t`: rc `1 1 1 1`.
- Mixed `x` on two failing archives in one dir plus `t -p`: rcs `1 1 1`.

**F5. A3, the wrong-password hint. BREAKS: it is attached to plain folders.** The hint is keyed on `password.is_some()`, not on the folder actually carrying an AES coder.
- `x -pPW` on the plain Copy archive `d_TTF_c1.7z` prints `CRC failed: sub-stream 1 of folder 0 (encrypted file): … Wrong password?`.
- `7zz t -pPW` on the same file says `ERROR: CRC Failed : m1`.
- The library `extract_with_password(1,"anything")` returns the same false `(encrypted file) … Wrong password?`.
- Sites: `src/read.rs:517` (the `extract(idx)` gate), `:1749` (streamed fold) and `:2709` (batch). The route code at `:2220` already uses `pipeline::aes_folder::has_aes_coder(folder)`. These three do not.
- Correct-password corruption on a real AES folder does carry the 7zz-identical hint (`CA_f0`, `CA_f1`: `(encrypted file) … Wrong password?`).
- The hint is missing on LZMA2+AES decoder-level errors. `7zz` prints `Data Error in encrypted file. Wrong password?`. Ours prints a bare `coder error` (`L_early`, `L_late`, `L_tail`).

**F6. A5, 400-call wall row with the corruption cycle. SURVIVES.** I built `big_c.7z` (2000×4 KB Copy members, all with digests, every 7th member corrupt, 8 MB folder). I ran `loop` pinned with `taskset -c 2`.

| Mode | ok | err | MISMATCH | `memo_counters()` |
|---|---|---|---|---|
| `cycle` 400 calls | 343 | 57 | 0 | (399, 1), 3.80 ms |
| clean control archive | 400 | 0 | n/a | (399, 1), 3.84 ms |
| `badonly` 400 calls | 0 | 400 | 0 | (0, 400) |
| `badfirst` | 339 | 61 | 0 | (394, 6) |

- The corrupt fill never caches: `badonly` has 400 misses and 0 hits, and every call refuses fresh.
- Hits on corrupt members still refuse through the re-hash path.
- The gate adds about 0.04 ms per 400 calls, so the 0.34x band holds.
- I did not run the real 32 MB `m2000s` set or a flock'd med-of-5.

**F7. A5, password-memo interleave. SURVIVES.** I ran `pw` on `r6_copyaes_empty.7z` with sequence `g1 b1 g1 b2 g2 n2 g2 b1 n1 g1`.
- The bad password refuses every time with the hint, and caches nothing.
- The next correct call hits the memo: `b1` then `g1` goes from (0,2) to (1,2).
- No-password calls get `encrypted content` and never read the memo.
- The corrupt-under-correct-password archive `CA_f0` refuses `g1` three times (0 hits) and serves `g2` OK.

**F8. A4, refusal class parity across routes. BREAKS only in the F3 and F5 classes.**
- For CRC failures, `t`, `x` and the library agree on the `CRC failed` class.
- For decoder errors: `7zz` gives `Data Error` and keeps the intact members. Ours gives `coder error`, extracts no intact members, and writes no files. `t -pPW L_late` reports `Ok: dd, Ok: e0, CRC FAILED: f0.bin` for an intact f0, where `7zz` says `ERROR … f2.bin`.

**F9. New: failing-`x` stdout claims files that were not written. BREAKS.** `src/cli.rs:1035-1041` prints `+ name -> path` and `Extracted N file(s).` for every stream-carrying member regardless of `decode_err`. On `U_late` and `L_*` it printed `+ f0.bin -> …` and `Extracted 5 file(s).` while only `dd/` and `e0` exist, then exited rc=1.

### Verdict

The extract-idx CRC ladder's round-6 state does **not** stand.
- **Breaks, by file and mechanism:**
  - F1(b): `extract_substream_slot` (`read.rs:559`) fails the whole folder on any decoder error, so intact members refuse (`7zz` rc=0). This is the sharpest break.
  - F3/F8: the failing-`x` route writes no data files on LZMA2 decoder-class failures; `7zz` writes the intact and partial members.
  - F5: the hint is keyed on `password.is_some()` at `read.rs:517`, `:1749` and `:2709`.
  - F1(a): `7zz` reports corruption of preceding solid members at rc=2 and ours does not, so the "matching 7zz" claim at `read.rs:405-410` is wrong.
  - F9: `cli.rs:1035-1041` over-reports written files on a failing run.
- **Row fix to suggest:** add LZMA2 Data Error shapes (the `U_late` and `L_late` classes) to the battery, since the six committed craft fixtures are all Copy.

Report-only: nothing was written to the repo tree.
