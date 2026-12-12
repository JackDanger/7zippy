**D1 and D2 break. D3 to D6 survive.** The extract(idx) claim does not stand: one row breaks on correctness and one breaks the "no SIGBUS" claim.

I tested at main `71cb2f8`, aarch64, 4 cores. I used a probe crate in `/tmp/brk` (about 160 MB, removable) and made no repo writes. `git status` shows `scripts/tmux-msg.sh` as modified. I didn't touch it, so it was already dirty or changed by another session.

**D1. Claim: the memo is keyed by (folder, route), so a password-less call can't be served an AES folder's decrypted bytes. BREAKS.**
- **Attack:** call `extract_with_password(0, right)`, then `extract_with_password(0, "WRONG-password")` on the same reader.
- **Command:** `brk pw corpora/fixtures/archives/bcj_lzma2_aes.7z bcj-chain-2026`
- **Output:**
  ```
  good: Ok(51200)
  wrong-after-good: Ok(51200)
  wrong-fresh: Err("... stream must start with a dictionary reset")
  counters (1, 1)
  ```
- **Result:** a wrong password gets the plaintext from the memo, while a fresh reader correctly rejects it. This is a wrong-password bypass within one reader. The route tag is only a `bool` (`src/read.rs:457`), and `MemoSlot` stores no password or key identity.
- **Minimal fix:**
  - Add a password fingerprint to `MemoSlot` and to the hit test. The `sha2` digest the KDF cache already uses works; never store the plaintext password.
  - On the hit path, compare the incoming password's digest against it.
  - Replace the `password_route: bool` field (`src/read.rs:322` area) with `Option<[u8; 32]>`.
  - Add a regression test: right password, then wrong password, expect `Err`.

**D2. Claim: truncated input errors cleanly, with no SIGBUS mid-run. BREAKS.**
- **Attack:** open the 8.2 MB `m2000s.7z`, then truncate it to 512 bytes from another thread after 20, 100 and 200 ms while one decode is in flight.
- **Command:** `brk race r.7z <ms> one|all`, with the file truncated via `set_len(512)`.
- **Output:** all six runs (3 delays × `extract(2)` and `extract_all`) died with `Bus error (core dumped)`, `exit=135`.
- **Result:** the span check at `src/read.rs:1158-1196` runs once, before the decode. The mapped bytes are read throughout the decode, so the race window is the whole decode (about 0.3 s here, minutes on a large archive). The receipt calls it "a much narrower race" (`study/extract-idx.md:149-151`), which is wrong.
- **What survives:** truncation before open, and truncation before the slice check, both error cleanly (D3).
- **Minimal fix:** either reword the receipt and `from_file` docs to say truncation during a decode still SIGBUSes, or close it:
  - install a SIGBUS handler, or
  - decode from a `read_at` / owned copy of the packed span instead of the live mapping.

**D3. Claim: `from_file` validates against the real length (open-time and slice-time). SURVIVES.**
- Truncated to 3,000,000 bytes: `Err(invalid argument: archive file is 3000000 bytes but the header's stream region needs bytes up to 8210398 (file truncated?))`.
- Cut to 20 bytes: `Err(... the 32-byte signature header must come first)`, exit 0.
- Truncation after open and before the call: `Err(packed stream 0 [0..8197386] lies beyond the archive file's current 512 bytes (file truncated?))` from `extract` on a memo reader, from a fresh reader and from `extract_all`.

**D4. Claim: the 400-call set takes about 0.35 s, with hits=398 and misses=1. SURVIVES.**
- **Command:** `taskset -c 0,1 brk memo /tmp/aud3/m2000s.7z 400`, five runs.
- **Output:**
  ```
  wall 0.308 / 0.294 / 0.282 / 0.282 / 0.283 s
  bytes 6537216, counters (398, 1)
  ```
- **Result:** the median is 0.283 s, faster than the receipt's 0.352 s; hits, misses and byte count match exactly. The CLI `7zippy x` on the same archive took 0.37 s wall and about 12 MB RSS, three runs. That is the same class as the memo set.
- **Caveats:**
  - I compared against the receipt's recorded `extract_all` numbers (0.296–0.359 s), not a fresh `extract_all` run.
  - The receipt's "best-in-class" comparison against `7zz` was not re-run.

**D5. Claim: the memo doesn't serve stale data after the file shrinks. NOT FULLY TESTED, so no verdict.**
- By code read, the hit path (`src/read.rs:456-468`) never re-checks the file. It serves the owned snapshot, so there is no SIGBUS and no corruption, only old-but-consistent bytes.
- My live probe was inconclusive because member 0 of `m2000s.7z` is empty and never populates the memo.
- Behaviour is not a break, but the receipt should say a memo reader outlives a truncation or rewrite.

**D6. Claim: purity is unchanged and the memo path wasn't regressed by later commits. SURVIVES.**
- The diff from `3693ba8` to HEAD adds no `extern "C"`, `asm!`, `Command::new` or `libc::` to `src`.
- Of the existing `src` matches for those patterns, three are test files (`layer3_per_coder.rs`, `layer5_cross.rs`, `layer8_shapes.rs`).
- The only post-memo commit touching `read.rs` is `9f801c1`, and it leaves the memo and file-length guard lines unchanged.
- `cargo test --release --lib -- memo truncated`: 5 passed, including `extract_memo_holds_one_folder_only` and `truncated_archive_from_file_errors_cleanly`.

**Verdict: the extract(idx) claim stands ONLY if every row survives, and D1 (wrong-password plaintext from the memo) and D2 (SIGBUS during a decode) break, so it does not stand.**
