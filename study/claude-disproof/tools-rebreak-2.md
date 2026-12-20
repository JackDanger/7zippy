# Post-tools re-break at 11f39a2: BROKEN (3 classes; the headline 9/9 rows survive)

**Verdict:** The headline 9-of-9 battery reproduced exactly, three times, on the same binary. The bare `-p` rule holds in both directions. But the state is broken in three ways: a data-loss bug in `x` (pre-existing, found while hunting), comp16's 0 coming from a dropped test class rather than a fix, and two receipt-tooling defects.

The only things I changed were the two receipts my own probes wrote to `/tmp/fleet-tools/DL`. My scratch directories (`/tmp/rb27*`) are deleted.

## Claims that survived

| # | Claim | Command | Measured | Result |
|---|---|---|---|---|
| S1 | 9 of 9 rows are clean | `ZFLEET_LANE=…/7zippy-p19 python3 -I scripts/fleet/zfleet probe` | build `11f39a2`; all 8 rows `[0]`; a4 `[23,3,3,1760]`; receipt `zfleet-DL-11f39a2-1797749534.jsonl`, digest `178f7f82e1095d71` | survived |
| S2 | Binary identity | `sha256sum target/release/7zippy` | `9365b082ab483cdd`. This equals the header `binary_sha256` and the single `row_bins` entry (the p19 path) in all three 11f39a2 receipts. I grepped every row script: `Z=`, `OURS=` and `h.py` all point at the p19 binary. No `?` entries in `row_bins`. | survived |
| S3 | comp16 is deterministic | the claimed receipt, my full probe, and my `probe --rows comp16,a4_compound` (`…1797749801`, `307a6d61c6606ab6`) | the same `DONE cases 645 runs 1290 bad 0` all 3 times; the sha256 of the `stdout_tail` text is `d1b0939bc824` every time; a4's tail is `08c1a4d6c660` every time | survived |
| S4 | The frozen-mtime craft is stable | same inputs with mtime pinned to 1e9: two runs of 7zz 23, a third after `touch -a`, and one run of 7zz 25 | all four archives hash `b30981f62ac62f08` | survived |
| S5 | `.sha` files are honest | `sha256sum` on each `.jsonl` | ab4524cb…, 178f7f82…, 307a6d61… all match their `.sha` files | survived |
| S6 | Bare `-p` on extract | `x -p -oDIR`, `x -oDIR -p`, `x ARC -p -oDIR`, run on mhe, non-mhe AES and plain archives | ours puts 0 files in the cwd every time; plain archives extract fully into DIR at rc 0, the same as 7zz 23 and 25 | survived |
| S7 | Bare `-p` on add | `7zippy a -p -mlzma2 made.7z a.txt`, with stdin empty, `\n`, or `pw\npw\n`; also `-p""` and `-p --` | rc 1 and no file, every time (message: "ours needs an interactive terminal") | survived |

Two notes on S7:
- **The claim's own command is invalid for the oracle.** Both 7zz builds reject `-mlzma2` with `E_INVALIDARG` (rc 2). `-mlzma2` is ours' own switch (`src/cli.rs:444`). Using the valid `-m0=lzma2`, 7zz reads the password from stdin: a piped `\n` makes 7zz itself write an empty-password 7zAES archive at rc 0. Ours refusing is stricter than the oracle.
- **Minor gap:** ours can't take a password piped on stdin, which 7zz can.

## Broken classes

### B1. `x` deletes a directory when a member has an empty name (data loss, rc 0). Pre-existing, serious.
- **Reproduce:** `printf hi | 7zz a -si s.7z` makes a normal 7zz archive whose member name is empty. Put `precious.txt` and `sub/p2` inside `OUT/`.
  - `7zippy x -oOUT s.7z` returns rc 0, prints `+  -> OUT`, **deletes `OUT/` and everything in it**, and leaves a file named `OUT` holding `hi`.
  - 7zz 23 and 25 both return rc 0, write `OUT/s`, and leave `precious.txt` and `sub/p2` alone.
- **Worse with no `-o`:** running `7zippy x s.7z` inside a directory deleted everything in that cwd, then failed with `IO error: Invalid argument (os error 22)`, rc 1.
- `e` mode refuses safely with `unsafe path in archive: ""`.
- **Root cause:**
  - `safe_output_path` (`src/cli.rs:961`) maps an empty name (or one made only of `.`) to `out_dir` itself.
  - `remove_dir_all(&dest)` then runs on it, at `src/cli.rs:1289`. The same pattern is at lines 1160, 1181 and 1199.
  - That `remove_dir_all` line was introduced in `dbaed09` on 2026-12-10.
- **How I found it:** replaying comp16's kept fixture `bad_11_66_flip114_x.7z` (encrypted header, one flipped byte). Ours accepted that corrupted header (rc 0) where 7zz reports "Headers Error", and the bad header decoded to an empty member name.

### B2. comp16's 0 comes from dropping the encrypted class, not from a fix
- Every MISMATCH in the saved runs (`e17/comp16_det*.out`) is a `pw=pw` case. Before the drop, the same script gave bad 0, 1, 2 or 3 from run to run. The receipted bad-1 was the `7zAES … mhe` cell.
- After pass-23 set `pw_cipher=None`, that class is never built, so the row can't flag it.
- **The divergence is still live on 11f39a2.** Replaying the kept fixtures with `-ppw`, 9 of 12 show ours writing a different byte count for the corrupted member than 7zz 23. For example, `bad_11_12_flip452`: f4 is 217 bytes from ours vs 204 from 7zz (the exact receipted row), and `bad_11_137`: f2 is 4000 vs 3933.
- **Conclusion:** the determinism claim holds; the claim that the bad-1 face is fixed does not.
- Also, 63 of 192 comp16 draws fail at archive creation (GENFAIL) and never run.

### B3. Receipt tooling
- **(a) Sibling fingerprint lies.** jumpzippy, jumpzippier, lockzippy and pippyzippy are all in the default build (`bcj`, `bcj2`, `aes`, `ppmd`). None of them is a git checkout: `git status` exits 128 with "not a git repository". `sibling_state()` (`scripts/fleet/zfleet:70-75`) still records them as `{"rev":"?","dirty_files":0}`, so four of seven compiled siblings are unfingerprinted but look clean.
- **(b) `.md` ignores `--rows`.** Line 204 writes `ROWS` instead of the filtered `rows`. My 2-row receipt `…1797749801.md` lists all 9 rows, while its `.jsonl` header correctly says `['comp16','a4_compound']`.
- **(c) Wrong cite.** `study/claude-disproof/tools-break.md` doesn't exist at p19/11f39a2. It's only in `7zippy-disproof/`.

## Pre-existing, noted only
On data errors and wrong passwords, ours exits rc 1 and 7zz exits rc 2. I saw this consistently across all 12 fixtures and the wrong-password cases.

## Disproof rows

| ID | Claim | Attack | Result |
|---|---|---|---|
| D1 | 9/9 clean | my own full probe | survived |
| D2 | comp16 deterministic | 3 runs, tail sha `d1b0939bc824` each time | survived |
| D3 | comp16's 0 means fixed | replayed the kept bad fixtures | **refuted** (B2) |
| D4 | Sibling fingerprint | `git -C ../lockzippy status` → rc 128 | **refuted** (B3a) |
| D5 | `.md` and `--rows` | filtered probe | **refuted** (B3b) |
| D6 | Bare `-p` on x and a | 6 orders × 3 archive types; 4 stdin variants | survived |
| D7 | Extraction safety (boundary hunt) | `7zz a -si` archive, then `x -oOUT` | **refuted** (B1, data loss) |
