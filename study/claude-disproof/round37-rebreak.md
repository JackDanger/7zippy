# Round-37 re-break: **BROKEN** (one new class in the round-37 code, one older class the round explicitly claimed, one minor diagnostic gap)

M1-P-9 mostly survives and the fifo/socket half of M1-P-10 survives. Three things don't:
- **R37-B1 (new):** at the zero-length-slot write site, the typed rewrite drops the `Law` kind, so the M1 symlink/hardlink law disappears there without a word.
- **R37-B2 (older, but claimed this round):** anti-items aren't handled the way 7zz handles them. 7zz deletes the file; ours writes a 0-byte file, or leaves the old file alone.
- **R37-B3 (minor):** when a law refusal aborts the run, the skip lines of members skipped earlier are never printed.

Every regression grid and every standing row is unchanged.

**Setup.**
- **Binary:** p19 `target/release/7zippy`, sha256 `10de8c1101ba67e2…`. A fresh `cargo build --release` at d3b7ec5 rebuilt the same sha.
- **Remote:** `origin/main` is d3b7ec5, with no successor commits.
- **Comparator:** "pre" is d7e7897 (the round-36 source), built from `git archive` into `/tmp/rb37/x/pre`, sha `4d2a116d…`.
- **Scratch:** `/tmp/rb37`. My lister is `/tmp/rb37/raw.sh` (a copy of `/tmp/rb36s/raw.sh` with `OURS` pointed at p19).
- **Harness hazard:** the old `raw.sh` and `/tmp/rb35/env.sh` point `OURS` at the `7zippy` checkout. That binary is now sha `1620ec8a…`, not the p19 build.

## R37-B1: the zero-length slot drops the Law kind (new in round 37; refutes "the zero-length-slot face rides the same law" and "the intent laws keep aborting")

At `src/cli.rs:2116`, `if let Err(ExtractWriteFailure::Io(e)) = write_extracted_file(...)` matches only `Io`. A `Law(Link|HardLink)` result falls through to `println!("  + {stored} …")` and `written += 1`. Before round 37 this site used `?` and aborted.

**Fixture:** I built `/tmp/rb37/zb.7z` with the crate's own `ArchiveBuilder`: `add_bcj2_file("w0", [])` plus `add_copy_file("z")`. `7zz l -slt` shows `w0 Size = 0, Packed Size = 10, BCJ2 LZMA:20`, so w0 has a real 0-byte sub-stream.

| seed in OUT | 7zz 23 and 25 (`-y`) | pre | ours |
|---|---|---|---|
| `w0` symlink to an outside VIC | rc 0, w0 replaced by a regular empty file | rc 1, `Cannot replace OUT/w0 : the destination is a symlink …` | **rc 0**, `L./w0` kept, prints `+ w0 -> OUT/w0` and `Extracted 2 file(s).` |
| `w0` hardlinked to an outside VIC | rc 0, replaced | rc 1, `… is a hardlink …` | **rc 0**, still hardlinked, `+ w0` printed |
| same faces with `e` | | rc 1 | **rc 0** |

- The victim's bytes and mode are untouched (`vic/h2 600 2 4`), so nothing outside OUT is damaged.
- But the M1 link law is gone at this face. The run reports a landing it never made, at rc 0. And "7zz prompts / ours refuses" turns into "neither replaces nor refuses".
- Ruled out at the same site:
  - Escape and dangling-parent chains (`d/w0` with `d` pointing outside, or `d` dangling) still abort before anything is written (`extract_file_targets`).
  - A non-empty `w0` dir still gets the K4 abort.
  - The fifo, socket and 444-in-a-writable-dir faces now match 7zz at rc 0.
  - 444 inside a 555 dir keeps going, rc 1, with the same landed set as 7zz.

So the leak is exactly the final-component `Link`/`HardLink` kinds at the zero-slot face.

## R37-B2: an anti-item is a delete in 7zz, and ours never deletes (older class; refutes "the anti-file branch acts identically")

I crafted anti-items with 7zz itself:
- `diff.7z`: `7zz u base.7z -u- '-up0q3r2x2y2z1w2!diff.7z' '*'` after deleting y. It has members `y` (Anti=+), `a` and `z`.
- `d2.7z`: an anti-only archive.

| seed y | 7zz 23 and 25 | pre | ours |
|---|---|---|---|
| absent | rc 0, no y | rc 0, **0-byte y created** | same as pre |
| OLDY 644 | rc 0, **y deleted** | rc 0, y is 0 bytes | same |
| 444 in a writable dir | rc 0, y deleted | rc 1, OLDY | rc 0, **0-byte y at 644** |
| fifo | rc 0, deleted | rc 124 | rc 0, 0-byte file |
| symlink to VIC | rc 0, **link deleted**, VIC intact | rc 1, link law | rc 1, link law |
| non-empty dir | rc 2, K4 `Cannot delete output folder`, a and z land | rc 1, K4 | rc 1, K4, a and z land |
| anti-only `d2.7z`, y=OLDY (644 or 444) | rc 0, **y deleted** | rc 0, OLDY kept | rc 0, **OLDY kept** |

- The streamed path (`cli.rs:1982`) writes an empty file for an anti-item.
- The no-streams path (`cli.rs:1781`, `continue`) does nothing at all.

The two branches disagree with each other and with 7zz. Round 37 made the 444 and fifo anti faces rc 0, but what they land is a 0-byte file where 7zz leaves nothing.

## R37-B3: the skip lines of earlier members are lost when a later law aborts (minor, diagnostic only)

- **emp2:** seeded `ro`=555, `ro/y`=444, plus `zz` (or `z`) as a symlink.
  - Ours: rc 1. It lands f, w2 and z, keeps OLDY, aborts at the link law.
  - Its whole output is `+ w2 -> OUT/w2` and then the law line. There is **no** `Cannot create OUT/ro/y … skipped` line.
- **n_symlinkdir + z symlink:** ours prints only `+ e/f` and the law line. The skipped `symlinkdir/x` is never mentioned.

The `return Err` on a law skips the `io_errors` tail, so the user isn't told that ro/y was skipped. This also affects the round-36 keep-going class, not only the empty-member one. 7zz without `-y` stops at its first prompt (rc 255), so this is our own convention's diagnostic gap, not a divergence in the landed set.

## Survived (measured)

- **M1-P-9:**
  - No string sniff remains on any decision site. A grep for `.contains(` in `src/cli.rs` and `src/read.rs` finds hits only inside `mod tests` (from line 2581), plus unrelated `cli.rs:448` (encryption text) and 2471 (`t` report count).
  - r37_n_symlinkdir (555/444): ours rc 1 lands e/f and z, keeps OLDX, prints the io wording. 7zz rc 2 lands the same set. pre loses z.
  - Absolute `-o /tmp/rb37/abs/ours/symlinkB/OUT` on rox: ours lands `e/f ro/x z`. pre lands `e/f ro/x` only.
  - **Multi-member hardlink** (ro_lzma2 with y hardlinked to VIC): ours rc 1, z not landed, wording `Cannot replace OUT/y : the destination is a hardlink …` with no keep-going text. pre skipped y and landed z with the false "keeps going" text. The symlink twin is unchanged.
  - **M1 grid** (`m1run.sh`): `diff /tmp/rb35/m1.out m1_new.out` gives **0 lines**. `diff m1_36.out m1_pre.out` also gives 0, which confirms the harness reproduces the old run.
  - **Wording:** byte-for-byte the same between pre and ours on 24 law faces (K2/K4 on k3_ms/mn/m2 with 6 seeds each, emp2 K4/escape/dangling, ro_lzma2 K4/escape, `-f 0` K2).
- **M1-P-10, empty files:**
  - emp2 at 555/444: ours rc 1 lands f, w2, zz and z with y=OLDY. 7zz rc 2 lands the same set.
  - Writable dir: y replaced, 644 at umask 022 and 600 at 077, the same as 7zz.
  - emp.7z: rc 0, y replaced at 644, the same as 7zz.
- **M1-P-10, non-regular dest:**
  - **FIFO:** ro_lzma2, emp, cpx (Copy) and the zero-slot member all give rc 0 with 7zz's landed set. There are zero rc 124; pre gives rc 124 every time.
  - **Busy FIFO:** with a RDWR holder, or with a draining `cat` reader, ours gives rc 0 and NEWY, the same as 7zz. Nothing reached the reader. pre fails with EINVAL or rc 124.
  - **Socket:** ro_lzma2, emp and zero-slot all give rc 0, replaced. No ENXIO.
  - **Chardev** (`mknod c 1 3`): ro_lzma2 and emp give rc 0, replaced, the same as 7zz. pre gives EINVAL. I skipped block devices because they aren't safe to write.
  - **FIFO in a 555 dir:** rox, emp2 and cpx give ours rc 1, the member skipped, the rest landed, the same as 7zz's rc 2 set. pre gives rc 124.
  - **strace:** each run shows `unlinkat("OUT/y")`, then `openat(O_WRONLY|O_CREAT…)`. There is never an open of the node itself.
- **M1-P-7/8:**
  - rox 555/444: rc 1, with 7zz's set.
  - rox and ro_lzma2 with a writable 444: rc 0, NEWX/NEWY.
  - rev and fonly landed sets: unchanged. a/b is 755 in ours vs 0 in theirs, the declared boundary.
  - Umask strace at 077: 0 probe or TMPDIR syscalls, only `/proc/self/status`, every dir 700.
- **Regressions:**
  - Whole-tree differential, ours vs pre: **2334 faces, 0 diff** at both umask 022 and 077.
  - dmx: **375/375 OK**, and pre and ours are byte-identical.
  - K-grid: 269 rows, pre and ours identical, and the g28+g77 rows (212) are identical to `kg36.out`.
  - Cap band: identical to `cap36.out`.
- **Standing rows, my own probe:** receipt `/tmp/fleet-tools/DL/zfleet-DL-d3b7ec5-1797853937.jsonl`, digest **`f210c32d1c5d776b`** (recomputed with sha256 and it matches), `binary_sha256` `10de8c1101ba67e2`, which matches the on-disk binary. pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.

## Boundary notes (not breaks)

- **`-f IDX` probe face:** the read-only replace isn't wired there. `-f 3` on ro_lzma2 with a 444 y in a writable dir gives rc 1, OLDY. `7zz x arc y` gives rc 0, NEWY. pre is the same, so this is older. The fifo on the probe face is fixed (rc 0, NEWY).
- **Cosmetic:** the first error line still prints twice.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B1 isn't a harness artifact | direct runs outside `raw.sh` (ours rc 0 with `+ w0` printed; pre rc 1), plus the source match at `cli.rs:2116` | survived |
| B1's mode change (764) | `stat vic/h2` after the run is still 600, so the 764 came from the harness's `chmod -R u+rwx` reaching the shared inode | refuted as a sub-claim; the core finding stands |
| B2 isn't 7zz-version-specific | 23.01 and 25.01, mixed and anti-only archives | survived |
| the grids are reproduced correctly | pre's M1 output equals `m1_36.out`, and the K-grid g rows equal `kg36.out` | survived |
| the probe is for this binary | `binary_sha256` vs `sha256sum`, and the digest recomputed | survived |

**Verdict: BROKEN.**
- **R37-B1:** the zero-length slot silently drops the M1 symlink/hardlink law, giving rc 0 and a false `+` line. It's new in round 37's typed rewrite.
- **R37-B2:** 7zz deletes on an anti-item; ours writes a 0-byte file or keeps the old one. It's an older class, but this round claimed it.
- **R37-B3:** skip lines of earlier members are lost when a later law aborts. Diagnostic only.

Everything else held: M1-P-9's no-sniff and hardlink-abort claims, the fifo/socket/chardev non-regular dest, the empty-file keep-going and replace faces, every regression grid, and all standing rows.
