# Round-36 re-break: **BROKEN** (2 classes inside the round-36 code, 2 older classes on the same open face)

Both M1-P-7 claims survive. M1-P-8 doesn't survive as worded. The new rescue path decides "abort vs skip" by substring-matching the error text, which includes the full path. That opens two holes:
- **B-1:** an ordinary IO failure on a path that contains "symlink" aborts the run and drops the later members.
- **B-2:** the hardlink refusal (the M1 law from round 30) no longer aborts, so 4 rows of the M1 grid moved.

Separately, the "the open face keeps going" claim misses two older classes:
- **B-3:** zero-size members get neither the keep-going nor the delete+recreate law.
- **B-4:** a FIFO at the destination hangs the run forever.

Every regression grid and every standing row is unchanged.

**Setup.**
- **Binary:** sha256 `e91fd950c026d924bd9df1…`. It is the same file in p19, in 7zippy (hard link) and in the disproof lane.
- **Close receipt:** `zfleet-DL-225d946-1797841692`, digest `5aaaaea3bfb844ca`, `binary_sha256` `e91fd950c026d924`, which matches the binary. `git diff 225d946 0c5c96c -- src` is empty.
- **Comparator:** "t6" is the round-34 build `/tmp/rb34/t6`.
- **Scratch:** `/tmp/rb36`. My lister `/tmp/rb36s/raw.sh` reads modes before any chmod.

## B-1: the rescue path's keep-going depends on the error text (refutes "the io-kind failures skip per-member")

At `src/cli.rs:1916-1918`, the rescue write aborts if `text.contains("symlink") || text.contains("escapes out_dir")`. That text includes `dest.display()`, which means the member path and an absolute `-o` path both count.

The faces: rox-shaped archives built by 7zz (members `e/f D/x z`), with `OUT/D` at 555 and `D/x` a 444 OLDX.

| face | z25 | ours |
|---|---|---|
| `D=plain` | rc 2, lands e/f, x=OLDX, z | rc 1, lands e/f, x=OLDX, **z** |
| `D=symlinkdir` | rc 2, lands e/f, x=OLDX, z | rc 1, **z lost**, `7zippy: cannot write OUT/symlinkdir/x: Permission denied` (t6's pre-fix shape) |
| `D=out_dir` | rc 2, lands z | rc 1, lands z (this site doesn't match on "out_dir") |
| unchanged rox, `-o /tmp/rb36/abs/plain_ours/OUT` | rc 2, `e/f ro/x z` | rc 1, `e/f ro/x z` |
| unchanged rox, `-o /tmp/rb36/abs/symlinks_ours/OUT` | rc 2, `e/f ro/x z` | rc 1, **`e/f ro/x` only** |

So an extraction into a directory whose path contains "symlink" falls back to the round-35 B-2 behaviour. The relative `-oOUT` form is unaffected, and the fd-pool replace route (ro_lzma2 with `-o …/symlinkB`, rc 0, NEWY) is unaffected too. The `e.to_string()` sites at 1899 and 2145 don't include the path, and I found no trigger for them.

## B-2: the hardlink law moved from abort to skip (a row outside the round-36 classes moved)

`refuse_stale_link_dest`'s hardlink text, `Cannot replace … the destination is a hardlink …`, contains neither "symlink" nor "escapes out_dir". So it is now classed as io-kind.

- **M1 grid** (`/tmp/rb30/bin/m1run.sh`, diffed against round-35's `m1.out`): the rows `hard`, `ehard`, `hard-y` and `ehard-y` moved. The landed set and outside target are unchanged (TGT intact, 36 outside rows). The line is now `Cannot create OUT/lnk : Cannot replace … hardlink … : the member is skipped (7zz keeps going: the unaffected members land)`.
- **Multi-member hardlink face** (ro_lzma2 with y hardlinked to an outside VIC):
  - 7zz without `-y`: rc 255, stops at the prompt, z is **not** landed.
  - 7zz with `-y`: rc 0, replaces y with NEWY, VIC untouched.
  - t6: rc 1, aborts, which matches the prompt face.
  - ours: rc 1, skips y, **lands z**, which matches neither 7zz face.
- The wording "7zz keeps going" is false at this face. The symlink twin still aborts (rc 1, `L./y` kept), so the two link laws now disagree.

## B-3: zero-size members don't get keep-going or delete+recreate (older code; refutes the scope of M1-P-8)

`src/cli.rs:1870` (`is_empty`/`is_anti`) and `1974` (the zero-length slot) still propagate with `?`. Members of `emp2.7z` in 7zz order: `ro/y w2 zz f z`, where `ro/y`, `w2` and `zz` are empty.

| seed | 7zz 23/25 | t6 = ours |
|---|---|---|
| `ro`=555, `ro/y`=444 OLDY | rc 2, lands f, w2, zz, z; y=OLDY | rc 1, **w2 and zz lost**, anonymous `cannot write OUT/ro/y` |
| `ro/y`=444 in a writable dir | rc 0, **y replaced (empty, 644)**, all members land | rc 1, y=OLDY, **w2 and zz lost** |

A single empty member (emp.7z, y=444 in a writable dir) does the same: 7zz replaces it at rc 0, ours keeps OLDY at rc 1. The anti-file branch shares this code path.

## B-4: a FIFO at the destination hangs the run (older code; on the open face)

`refuse_stale_link_dest` lets a FIFO through (its link count is 1), and `std::fs::write` then blocks on the open. I measured it on ro_lzma2, emp.7z and the Copy-coder cpx.7z:
- 7zz 23/25: rc 0, the FIFO is replaced by a regular file, z lands.
- t6 and ours: **rc 124** (killed by the 20 s timeout), FIFO left in place, later members never written.

Anyone who can write into the output directory can plant one. A socket at the destination is milder: ours rc 1, the member is skipped and z lands; 7zz replaces it at rc 0.

## Survived

- **M1-P-7:**
  - **Umask x TMPDIR matrix** (umask 077/000/022/027/002 x TMPDIR `/tmp`, `/nonexistent`, `/proc`, on r36_m777): every directory row equals 7zz 23 and 25. For example 077 gives 700 everywhere and 000 gives 777.
  - **Concurrency:** 40 concurrent runs alternating 077/000, 0 mismatches.
  - **Planted witness:** the `7zippy-umask-probe-99999-{0,1,2}` dirs are untouched; `ls -laR` differs only in the parent's link count.
  - **strace** (`%file,umask`): 0 probe-named syscalls, 0 TMPDIR syscalls, and one `openat("/proc/self/status")`.
  - **procfs hidden:** `unshare` is refused on this box (writing `uid_map` gets EPERM). Instead, `strace -P /proc/self/status -e inject=openat:error=ENOENT` (injected once per run) sends the run down the `umask(0)`+restore path. At 077/000/027/022 the directories land 700/777/750/755, all exact.
  - **Umask line format:** `trim()` plus a radix-8 parse handles the `\t0077` form.
- **M1-P-8 as measured:**
  - rox `x`: ours rc 1 lands e/f, OLDX, z; 7zz rc 2 `Cannot delete output file`.
  - rox `e`: ours rc 0 NEWX, the same as 7zz.
  - ro_lzma2: rc 0 NEWY at 644 under umask 022 and 600 under 077, the same as 7zz.
  - A 000-mode y in a 777 dir under umask 022 is recreated at 644, the same as 7zz.
  - Copy-coder twins: ro_copy rc 0 NEWY; cpx rox rc 1 with z.
  - `-f 0..3` on rox: identical to t6.
  - Pre-existing 444 directory: ro_lzma2 `e`=444 is at parity. rox `ro`=444 now lands z like 7zz, an intended round-36 move.
  - Intent laws: K4 (k4late, k4first) still aborts, identical to t6. The K4 empty-dir residue hasn't moved: k4late leaves `a/b/c` and `e` empty, the same as t6.
- **M1-P-5 and M1-P-6:**
  - lsub (`lnk.sh` at umask 022/000/077): ours rc 1, VIC/sub=700, no file outside OUT.
  - rev with `a:000 a/b:000`: e/f lands. The a/b boundary is the declared one: 755 in ours, 0 in theirs (shown as 700 by the harness).
  - fonly with `a:000`: e/f lands.
  - Trailing-data warning: l, t and x all rc 0, printing `There are data after the end of archive`.
- **Regressions:**
  - ours vs t6 whole-tree differential: **2310 faces, 0 diff** at both umask 022 and 077.
  - dmx matrix: **375/375 OK**. The 30 lines that differ from round 35 are a same-named m600/m777 fixture swap, and every row is OK under both sets.
  - K-grids: 269 faces, **identical** to `kgrid35.out` after sorting (the same 34 standing DIFF rows).
  - cap band: identical to `cap.out`.
  - M1 grid: identical except the 4 B-2 rows.
- **Standing rows, my own probe:** receipt `/tmp/fleet-tools/DL/zfleet-DL-657fc0f-1797843438.jsonl`, digest **`7fac7c0eb4461d43`**, `binary_sha256` `e91fd950c026d924`, which matches the on-disk binary. 657fc0f has no `src/` diff against 0c5c96c. pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.

## Notes and older boundaries (all identical in t6)

1. **The existing file's mode survives an in-place replace.** A writable existing file is truncated, not recreated, so it keeps its mode while 7zz recreates it at its formula (644 under 022). Measured:
   - y=600 stays 600; 7zz gives 644.
   - y=666 stays **666** (still world-writable); 7zz gives 644.
   - y=4755 becomes 755 (the kernel clears setuid); 7zz gives 644.
   - e/f=666 under a 444 dir stays 666.
2. **The fresh-file mode residual recorded in round 33.** Under umask 000 a stored 664 lands 666 in ours and 664 in 7zz. `face.sh`'s `chmod u+rwx` displays these as 766 vs 764, so read file modes with `raw.sh`.
3. **Duplicate error line (cosmetic).** The first error still prints twice: once as the per-member line and again as the final `7zippy:` line.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B-1 is real, not a harness artifact | same archive, absolute `-o …/plain_ours` vs `-o …/symlinks_ours`, plus the source line at `cli.rs:1918` | survived (z lost only under the "symlink" path) |
| B-2 rows moved | diff of `m1run.sh` output against round-35's `m1.out` | survived (4 rows, wording only, TGT intact) |
| B-3 isn't specific to one archive | emp.7z and emp2.7z, 555 dir and writable dir | survived (later empty members lost, OLDY kept) |
| B-4 isn't specific to one coder | LZMA2 and Copy archives, and an empty member | survived (rc 124 every time) |
| the injection actually took the fallback path | the injected count in the strace log and the landed directory modes | survived (injected once per run, modes exact) |
| the probe receipt is for this binary | `binary_sha256` vs `sha256sum`, and `git diff 0c5c96c 657fc0f -- src` | survived |

**Verdict: BROKEN.** B-1 (a path containing "symlink" aborts the keep-going) and B-2 (the hardlink law moved to skip) come from the round-36 rescue rewire. B-3 (zero-size slot) and B-4 (FIFO hang) are older classes on the open face that the round claims to cover. M1-P-7, every regression grid and every standing row survived.
