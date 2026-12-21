# Round-33 re-break report

**Verdict: BROKEN, in two classes.** Neither one is a regression from round 33: the round-31 (37f6cd6) and round-32 (8e7a87c) builds behave the same way. Both sit inside the round-33 claims as written, though, and one of them destroys user data at rc 0. K1-R-4 survived, and so did the mode formula itself.

I changed nothing in the repo. Scratch is under `/tmp/rb33` (`bin/craft.py dmx.sh lk.sh lk2.sh oo.sh cls.py`, plus the `af/` and `arc/` fixtures). The 8e7a87c baseline was built out-of-tree with `git archive` into `/tmp/rb33/w/tgt`.

## Identity and standing rows
- **Close receipt:** `zfleet-DL-ae9602c-1797816354`, digest `5da2b87956cda8b4`. Its `binary_sha256` `da506fe7f2acb300` matches `sha256sum target/release/7zippy` in p19 (`da506fe7f2acb300…`).
  - Like round 32, this receipt exists only in 7zippy-disproof (f2fe7fd) and `/tmp/fleet-tools/DL`, not in p19's `docs/board/fleet-receipts/`.
- **My probe:** `zfleet-DL-f2fe7fd-1797817540.jsonl`, digest `36a2e726e1bac6b7`. Its `binary_sha256` and row_bins (the p19 binary) are both `da506fe7f2acb300`.
  - pristine130, exh_lzma/lzma2/delta, patch512, comp16, props300 and fork all came back ok with count 0.
  - a4 was `[23, 3, 3, 1760]`, so 1760 stands.
  - Load was 0.44 before and 1.44 after.
  - The lock stamp was `HOLDER=rb33-rebreak PID=1124205 START=1797817493`. The previous stamp (`rb32-rebreak PID 4135332`) belonged to a dead process.
- **Successor commits:** there are no `src/` commits after ae9602c on origin/main.

## C1: M1-A-3. A zero-size end header with a nonzero offset turns non-archive bytes into an "empty archive" that gets rebuilt, losing data at rc 0
The craft (`/tmp/rb33/af/zhdr_doc.7z`, 1192 bytes) is:
- a valid start header with `next_header_offset=1160`, `next_header_size=0` and `crc=0`,
- followed by 1160 bytes of user text.

Command, by hand, for each binary:
```
cp zhdr_doc.7z hz/out.7z; cd hz; $B a out.7z in.txt </dev/null
ours ae9602c / 8e7a87c / 37f6cd6 : rc=0  1192 B → 96 B  (md5 ccc06a07 → 17461577), doc lines left 0
7zz 23.01 / 25.01                : rc=2  "Open ERROR: Cannot open the file as [7z] archive", file byte-exact, 40/40 doc lines
```

| face (`af.sh`) | 7zz 23 | 7zz 25 | ours |
|---|---|---|---|
| `zhdr_doc`: nhs 0, offset = EOF, 1160 B of text | rc 2, kept | rc 2, kept | **rc 0, replaced** |
| `zhdr_multi`: multi.7z's 9194-byte body behind an nhs-0 header | rc 2, kept | rc 2, kept | **rc 0, replaced** |
| `emptyN` (offset 16), `zhdr_off1` (offset 1) | rc 2, kept | rc 2, kept | **rc 0, replaced** |
| `zhdr_crc`: offset 0, size 0, crc `deadbeef` | rc 0 | rc 2 | rc 1, kept (7zz builds split; ours is the safe side) |
| `zhdr_short`: offset past EOF | rc 2 | rc 2 | rc 1, kept |
| `zhdr_huge`: offset 2⁶⁴−32 | rc 2 | rc 2 | rc 1, kept |

- **Cause:** `src/cli.rs:445-485`. `read_archive` accepts `nhs=0` with any offset as an empty archive. The span gate `32+off+size < len` then sees zero trailing bytes, so the rebuild replaces the file.
- **Read side:** `ours l zhdr_doc.7z` prints `0 file(s)` at rc 0, where 7zz says "Is not archive".
- **What does trip the gate:** with offset 0, every trailing face refuses. That covers `empty1`, `emptyN1` and `unk1`.

## C2: M1-P-3. "Existing dirs re-applied" fails when the existing dir is unsearchable
On the streamed route, `cli.rs:1644` runs `extract_file_targets` and then `extract_all_to_targets`. Both open or create member files before the dir-entry loop at `cli.rs:1689-1711` reaches `apply_dir_entry`. 7zz chmods each dir in entry order, so it re-applies first and then writes.

strace on ours (`OUT/e` pre-existing at mode 000, `m755.7z`, umask 022):
```
903055 openat(AT_FDCWD, "OUT/e/f", O_WRONLY|O_CREAT|O_CLOEXEC, 0666) = -1 EACCES   ← member write first
903054 fchmodat(AT_FDCWD, "OUT/e", 0755) = 0                                       ← dir entry afterwards
```

| pre-existing at mode 000, umask 022 | 7zz 23 / 25 | ours (all three builds) |
|---|---|---|
| `OUT/e` (holds `e/f`) | rc 0, e=755, f and g land | rc 1 `invalid header: extract write: Permission denied`; e=755 and both files land (rescue path). Wrong rc and wrong wording. |
| `OUT/a` (ancestor of `a/b/c/g`) | rc 0, everything lands | **rc 1 `IO error: Permission denied`; a stays 000, nothing lands** |
| only `OUT/d` (empty dir entry) | rc 0 | rc 0, matches |

- **Scale:** in the matrix, all 22 archives × 5 umasks × PRE=000 differ the same way. The failure is deterministic: 20 of 20 runs gave rc 1.
- **Answer to the chmod-timing lane:** ours writes members before applying dir modes, and 7zz does the reverse. Because of the formula's `|0700` floor, that order is only observable through pre-existing dirs like these.

## What survived (command → result)
- **Mode law, my own matrix** (`dmx.sh`): 22 header modes × umask {000, 002, 022, 027, 077} × existing dir {none, 777, 700} gave **330/330 OK** on all three binaries.
  - The modes were 000, 100, 300, 400, 500, 555, 600, 700, 711, 750, 755, 775, 777, 1777, 2750, 4755, 6777, 7777, 1700, 0070, 0007, plus a mixed archive.
  - No-unix-attr crafts (0x10 only, a unix word with no file type, high bits with no 0x8000 flag) gave 27/27 OK; the created shape is kept.
  - Round-32 `dm.sh` panel plus the r33/r32d fixtures at 002/022/077: every dir mode matches. The 17 DIFFs are file modes only, which is the recorded file-mode boundary.
- **Streamed dir entry onto a link** (`lk.sh`, `lk2.sh`):
  - dstream777, dpar and dchild (copy and lzma) with OUT/d pointing out, in, or through a chain: ours refuses, V stays 755, and `real` is never chmodded.
  - With a child `d/y` and an outside link, ours writes nothing outside, while 7zz writes `V/y`.
- **M1-A-3 trailing data** (`af.sh`): every face refuses with the file kept and all members intact. That includes +1, +70 G, cat2, **cat3**, catrev, a bare-signature tail, a header-copy tail, +64 MiB, **+5 GiB**, and **unkcoder +1 / +70** (7zz rc 2; ours also refuses on the trailing rule).
- **`-mhe`** (my own `-pk` archive): with no password 7zz gives rc 255 and ours rc 1; with `-pk` 7zz appends and ours refuses with the capability wording; with the wrong password everyone refuses. The +1-byte variant refuses everywhere. Nothing was lost on any face.
- **K1-R-4** (`kk.sh` on x and l): 32 names give 64/64 OK. They include the cap faces, u32/u64 wrap-into-band (`a.z4295015873`, `a.z18446744073710600193`, `a.z36893488147420151809`), `.Z`, `.z1048577` with no base, trailing dot, 255-byte zero/one/in-band names, and `a.z1048578.z01` (refuses).
  - The 1048578-digit name can't exist: NAME_MAX is 255.
- **Round-31/32 grids:** g77 and g28 on x and l, plus the K1-R-3 panels m2/mn/ms × 19 names. Refuse/land verdicts match row-for-row. The only DIFFs are the documented intra-run convention (7zz rc 255 keeps the first writer; ours refuses pre-extraction) and the s.002/s.1/s.z1 convention rows.
- **M1 twelve faces** (real_lnk and empty_lnk × 6 faces × ±`-y`): all 24 kept `tfile=TGT` on every binary, with ours at rc 1.
- **Differential ae9602c vs 8e7a87c** (`oo.sh`, 1 734 faces including my archives):
  - umask 077: 348 diffs, of which 302 are dir-mode only.
  - umask 002: 186 diffs, of which 140 are dir-mode only.
  - The remaining 46 per umask are all owner-bit-lacking headers (ro500, ro500empty, m0007…m600, m4755, m6777). There the new build applies the `|0700` floor and the old build landed the raw mode and failed to write; some rows also carry harness residue from unremovable 500/400 dirs left by the old build.
  - Those same modes are 7zz-confirmed OK in the 330-row matrix. **Nothing outside the mode-law class moved.**

## Boundary notes (no byte loss)
- **Memory:** to refuse the +5 GiB face, ours used **maxrss 5.0 GiB** (7zz: 5.6 MB). The cause is `std::fs::read(archive)` at `cli.rs:467`, plus the parse.
  - Under `ulimit -v 2000000` it still refuses with the file kept, but the wording changes to "does not parse as an archive".
- **Wording nit:** with the correct `-p` supplied on `-mhe`, the message still ends "ours refuses without one".
- **Claim wording refuted (predates round 33, matches 7zz):** a dir entry `d/e` with no `d` entry, with `OUT/d → ../V` (or a chain), **creates `V/e` outside OUT and chmods it**, at rc 0. All three binaries do this; 8e7a87c landed 777 there. A pre-existing outside `V/e` is never touched.
  - So "chmod never follows … an escaping chain anywhere" is overstated for newly created dirs.
  - It also conflicts with ours' own file-side law, which refuses `OUT/d/y` on the same link.
- **Umasks that mask owner bits** (0700, 0770, 777): 7zz keeps going and chmods the later sibling dirs, while ours stops at the first failure. This is the recorded "7zz keeps going after a refusal" boundary.
