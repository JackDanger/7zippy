# Round-35 re-break: **BROKEN** (2 classes, both predate round 35; 0 regressions)

The two classes are B-2 (the keep-going law doesn't cover failures at file-open time) and B-1 (the umask probe falls back to a hard-coded value). Neither is a regression: the round-34 build (6e42c91) and the ae9602c build behave the same. But each sits inside code round 35 rewrote, and each refutes a round-35 claim as worded. Everything else survived: the M1-P-5 escape restoration, the keep-going faces that were claimed, the intent aborts, the warning (bounded), every regression grid, and the standing rows.

**Setup.**
- **Binary under test:** the p19 binary, sha256 `0a297320fa9d8c1d…`. It is the same file as `7zippy/target/release/7zippy` (hard link) and the same sha as the disproof lane's binary.
- **Close receipt:** `zfleet-DL-23a50f6-1797833423`. It was built from fix35b's 23a50f6, whose tree equals a6a83ee except for docs. Its `binary_sha256` is `0a297320fa9d8c1d`, which matches.
- **Comparators:** "t6" is 6e42c91 (`/tmp/rb34/t6`), "ae9602c" is `/tmp/rb34/tae`.
- **Scratch:** scripts in `/tmp/rb35/bin`, fixtures in `/tmp/rb35/arc`.

## B-2: the keep-going law misses failures at file-open time (claim refuted)

The claim is "a per-member OS-kind IO failure lands the unaffected members". That's false whenever the EACCES happens when the destination file is opened, rather than while its parent dirs are being created.

The archive is 7zz-built, solid LZMA2, with members `e/f ro/x z`. Before the run, `OUT/ro` is 555 and `OUT/ro/x` is 444. Command: `bin/face.sh arc/rox.7z`.

| build | rc | landed |
|---|---|---|
| z23 / z25 | 2 (`Cannot delete output file : errno=13 … OUT/ro/x`, `Sub items Errors: 1`) | e/f, ro/x=OLDX, **z** |
| t6 / ours | 1 (`cannot write OUT/ro/x: Permission denied`) | e/f, ro/x=OLDX, **z missing** |

That is exactly the round-34 C2 shape: one EACCES, and the later members are lost.

Variant: a 444 file `y` in a writable dir (`arc/ro_lzma2.7z`). Both 7zz builds replace y with NEWY at rc 0 and land z. Ours keeps OLDY, exits rc 1 and drops z. The same thing happens under `e`. With the Copy coder, z survives only because the rescue path picks it up.

**Root cause** (`src/cli.rs` around 2045): keep-going only captures failures from `create_dir_all(parent)` and `remove_stale_member_dir`. Destination files open lazily at their first write, through the fd pool. An open-time EACCES therefore comes back as a decode error, takes the rescue branch, and aborts at `write_extracted_file(...)?`. The code comment says it covers "EACCES anywhere in the member's own create chain" and "a full disk". Neither is true: mid-stream EFBIG (`ulimit -f 100`) aborts too, although there 7zz also stops, so that face is parity by accident.

## B-1: the umask probe falls back to a fixed value

`extract_umask` falls back to `0o755`, which amounts to assuming umask 022, whenever it can't create its probe directory. That directory lives in `$TMPDIR` under a predictable name: `7zippy-umask-probe-<pid>-<counter>`, with the counter starting at 0.

| face | ours `d` (777 in header) | 7zz 25 |
|---|---|---|
| `umask 077`, `TMPDIR=/nonexistent` or `/proc` | **755** | 700 |
| `umask 000`, `TMPDIR=/nonexistent` or `/proc` | 755 | 777 |
| `umask 077`, probe name pre-planted (`bash -c 'mkdir /tmp/7zippy-umask-probe-$$-0; exec 7zippy x …'`) | **755**, and the run's `remove_dir` deleted the planted dir | 700 |

So a umask-077 user gets world-readable directories. Another local user on a shared `/tmp` can force this by planting probe names, which is the "shared name" collision class reached a different way. ae9602c also gives 755, and my independent scratch build reproduces it.

What the round claimed about the probe does survive:
- 200 concurrent runs alternating umask 077/000 gave 0 mismatches and left 0 probe dirs behind.
- `cargo test --lib cli:: --test-threads=64` passed 55/55, three times.

## Survived

- **M1-P-5, the lsub face** (`bin/lnk.sh`, both the committed and the scratch lsub archive): at umask 022, 000 and 077, ours exits rc 1 with VIC/sub=700, no file written, identical to ae9602c. 7zz follows the link and lands VIC/sub at 755/777/700.
- **Umask cached once — 5k-dirs wall** (med-of-5, under the flock, load 1.83 before and 5.18 after, so the window was contested): ours 635 ms fresh / 510 ms re-extract, vs ae9602c 781/652 and t6 794/785. The ordering holds; the absolute numbers are above the claimed 546/403 because of load.
- **M1-P-6 as claimed:**
  - rev at `PRE a:000 a/b:000`: e/f is byte-equal to both 7zz builds, rc 1 vs their 2.
  - fonly at `a:000`: e/f lands.
  - **Ours does chmod their 0:** a/b ends 755 in ours and stays 0 in theirs (confirmed at umask 022 and 077). That's the declared boundary.
  - Directory failures inside a landed set (OUT/q is a file, or OUT/ro is 555): the final tree matches 7zz 23/25 exactly, where t6 aborted.
  - `-f IDX` on indices 0/1/4/5: identical to t6.
- **Intent laws still abort, even with an IO failure in the same run:**
  - K4 (k4late/k4first, an SDIR seed plus `a:000`): rc 1, nothing written after the refusal.
  - Duplicate paths (dup.7z, which goes through the collect route): `Cannot replace OUT/x` aborts, identical to t6.
- **Trailing-data warning:** rc 0 and the exact text `There are data after the end of archive` on every x/l/t face (off0_text, off0_valid, off0_1b, the zero-filled and text tails, a real archive with a tail). The 300 MiB tail is read with 3912 bytes total and 2.4 MB RSS. The `a` face still refuses (rc 1, KEPT) on both the small and the 300 MiB tail. The nhs-0 offset shapes still refuse at rc 1.
- **Regressions, all with no delta against round 34:**
  - ours vs t6 whole-tree differential: 2286 faces at UM=022 and 2286 at UM=077, **0 diffs**;
  - dmx matrix: 375/375 OK, byte-identical to `dmx330.out`;
  - M1 twelve and m1e: identical to round 34, outside `tfile=TGT` intact 12/12;
  - K-grids: 267 faces, ours vs t6 0 diff lines;
  - cap band: x 32/32 and l 32/32 OK, x identical to round 34.
- **Standing rows, my own probe:** receipt `/tmp/fleet-tools/DL/zfleet-DL-5022186-1797836368.jsonl`, digest `7e48fb34009c5ae0`, `binary_sha256` `0a297320fa9d8c1d` (matches on-disk p19). 5022186 descends from a6a83ee with no `src/` diff. pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`. I re-parsed both receipts' raw output tails myself and got the same counts.

## Notes and pre-existing boundaries (all identical in t6 unless stated)

1. **Warning goes to a different stream:** 7zz prints it on **stdout** (twice for t/x, plus the `Warnings: 1` tails); ours prints it once on **stderr**. Same rc, same bytes.
2. **Directory entries follow an escaping link (also ae9602c):** an archive with only `L/sub` and `L/new`, where OUT/L points outside, exits rc 0. It creates VIC/new outside OUT and chmods VIC/sub from 700 to 755/777, the same as 7zz. File members under that link are refused, though. The comment at the dir-entry loop ("the escape chain never reaches here") is false.
3. **rc flip with the same tree:** rev with only `a/b:000` gives ours rc 0 vs 7zz rc 2. 7zz fails `Cannot create folder OUT/a/b/c` before its own chmod; ours' pre-pass chmods first.
4. **Bytes move:** with `OUT/ro` at 555 and `ro/x` at 644, ours truncates and rewrites x with NEWX at rc 0. 7zz can't delete it and keeps OLDX at rc 2, so ours overwrites a file 7zz leaves alone.
5. **Mid-stream EFBIG:** every build leaves the 102400-byte partial (a seeded file is overwritten too). On the Copy coder, ours also lands `z_small` where 7zz stops.
6. **Empty-dir residue on K4 abort:** ours leaves an empty `OUT/e/` after the abort.
7. **Duplicate error line (cosmetic):** the first IO error prints twice, once as the per-member line and again as the final `7zippy:` line.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B-2 reproduces | re-run on my scratch build (`/tmp/rb35/tgt`), and on rox plus ro_lzma2 under both x and e | survived (rc 1, z missing) |
| B-1 reproduces | scratch build, umask 077, TMPDIR=/nonexistent | survived (755) |
| receipt counts | re-parsed `stdout_tail` from both receipts | survived |
| binary identity | sha256 of p19, the disproof lane binary, and the receipt | survived |

Nothing in the repo was changed. My only writes outside `/tmp/rb35` were the fleet lock stamp (`/tmp/jz-fleet/bench.lock`) and the probe receipt in `/tmp/fleet-tools/DL`.
 on the receipts |
