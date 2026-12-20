# Round-29 re-break at f697a08: **BROKEN**

The three round-29 laws hold: L1 (a directory member never deletes a user's file), L2 (`.` and `./` land at `OUT/_`) and L3 (`e` mode follows the same alias law). K2, K3, K4 and all nine standing rows match their claims row for row.

The round's headline is "the dir-safety law at every face", and it fails on one face nobody had tested: **a user's symlink or hard link at a member's path**. Ours writes through it and overwrites a file outside `OUT` at rc 0. Both 7zz builds refuse without `-y`, and with `-y` they replace the link, not its target. This class is older than round 29: the ea9c9d7 binary does the same. Separately, K1's "full strip-ext" is not full: numeric volume suffixes (`.001`, `.01`, `.00`, `.0001`) give the wrong alias.

**Setup.** I tested the f697a08 binary at `p19/target/release/7zippy`, sha256 `23b407c343c7743a`, the same hash as the `binary_sha256` in both f697a08 receipts. The brief's `ed63269746572f41` does not match anything I found; it should be corrected before banking. The oracles were 7zz 23.01 (`/usr/local/bin/7zz`) and 25.01 (`7zippy/vendor/bin/7zz`). The harness is `/tmp/rb29/bin/face.sh`, the round-28 script plus a `PRE=` hook and symlink display. Every face runs in a fresh `OUT` seeded with `precious.txt` and `sub/p2`, with stdin from `/dev/null`. `ZARGS=-y` goes to 7zz only.

## Break classes

**M1. Ours writes through a user's symlink or hard link, rc 0, with or without `-y`.** This is new, it predates round 29, and it writes outside the out dir.

The cause is `src/read.rs:1957-1965`. The output file is opened with `OpenOptions::new().write(true).create(true).truncate(false).open(dest)` and then `set_len(0)`. That follows symlinks and reuses a hard-linked inode. The `fs::write` sites at `src/cli.rs:1079/1129/1139/1185` behave the same way. Each tool got its own outside target:

| Face (member `lnk` = `hi`) | 7zz 23 / 25, no `-y` | 7zz 23 / 25, `-y` | ours |
|---|---|---|---|
| `OUT/lnk -> /tmp/rb29/os/<t>/tfile` (crafted `sl3.7z`) | rc 255, target `TGT` | rc 0, link replaced by a regular file, target `TGT` | **rc 0, `+ lnk -> OUT/lnk`, target now `hi`** |
| the same, 7zz-authored `real_lnk.7z` (`7zz a real_lnk.7z lnk`) | rc 255 | rc 0, target `TGT` | **rc 0, target `hi`** |
| dangling `OUT/lnk -> …/newfile` | rc 255, no file created | rc 0, no file created | **rc 0, `newfile` created outside `OUT`** |
| hard link `ln …/tfile OUT/lnk` | — | rc 0, target `TGT` | **rc 0, target `hi`** |
| `e` mode, member `q/lnk` over the symlink | — | rc 0, target `TGT` | **rc 0, target `hi`** |
| ea9c9d7 binary (`/tmp/rb28/target/release/7zippy x real_lnk.7z`) | | | rc 0, target `hi` (so it predates this round) |

The alias paths are guarded. `OUT/_` or `OUT/precious_backup` as a symlink gives ours rc 1 with "Cannot replace … a file already exists", and the target stays `TGT`. Only named members leak.

A directory member over a symlink to a directory (`sl1.7z`) is a smaller divergence: 7zz gives rc 2 with "Cannot create folder", ours gives rc 0, and nothing is lost.

**K1-R. The numeric-volume suffix residue (rc 0, wrong name).** I copied a 7zz `-si` archive to each name:

| archive | 7zz 23.01 / 25.01 | ours |
|---|---|---|
| `a.001` | `OUT/a~` | `OUT/a` |
| `v.0001` / `w.00` / `u.01` | `v~` / `w~` / `u~` | `v` / `w` / `u` |
| `a.7z.001` | `OUT/a` | `OUT/a.7z` |
| `c.zip.001` | `OUT/c` | `OUT/c.zip` |
| `a.z01` | rc 2 | rc 0, `OUT/a` |

7zz removes the volume suffix first and then applies the extension law. `l` diverges the same way: on `q.001`, `7zz l` shows `q~` and ours shows `q`.

## Divergences with no data loss

- **More dot names refused.** 7zz writes `OUT/_` (or `OUT/d/_`, `OUT/sub/_`) at rc 0 for `./.`, `././`, `//`, `/`, `/.`, `..`, `../`, `d/..`, `d/../`, `sub/..` and `sub/../..`. Ours gives rc 1, with either "unsafe path in archive" or "a member owns this returned path". Nothing is lost. L2 as claimed (`.` and `./`) does hold.
- **Trailing backslash.** For a member named `d\` or `.\`, 7zz writes a file with that literal name. Ours makes a directory `d\/` with `_` inside.
- **Listing dot names.** `7zz l report.7z` prints `.` and `./`; ours prints `_`.
- **L1 wording.** Ours says "Cannot create folder : OUT/notes.txt : a file already exists (7zz prompts; ours refuses non-interactively)". 7zz never prompts here; it errors at rc 2 with and without `-y`. The wording misstates the oracle.
- **Same archive, dir `d` then file `d`.** 7zz gives rc 255 and leaves an empty directory `d`. Ours gives rc 1 and leaves a file `d` = `hi`.
- Outside the dir-safety scope: 7zz extracts an archive behind an `MZ` prefix (`sfx.exe`, rc 0, writes `sfx`) and ours rejects it as bad magic. 7zz also sets `-r--------` from the archive's read-only attribute; ours writes `rw-rw-r--`.

## Claim by claim

| Claim | Attack | Result |
|---|---|---|
| L1: 7zz-authored `real_dirover.7z` | `SEED="notes.txt=MY_NOTES" face.sh l1 real_dirover.7z o`, then again with `-y` | **Survived.** 7zz gives rc 2 with "Cannot create folder : OUT/notes.txt" (25.01 adds "errno=17 : File exists"). Ours gives rc 1. `notes.txt` is unchanged (9 bytes, `103171b5`) in all three, and `x` is extracted in all three. |
| L1 variants | nested `a/b` directory over file; implicit parent `notes.txt/y`; crafted dir-then-file and file-then-dir | **Survived:** nothing deleted, ours rc 1 against 7zz rc 2. Two non-loss divergences, listed above. |
| L1 at "every face" | the symlink and hard-link faces | **BROKEN (M1).** |
| L2 | 7zz `-si.` `report.7z` and `-si./` `rep2.7z` with `SEED=report=MY_REPORT` / `rep2=…` | **Survived.** All three give rc 0, write `OUT/_` = `hi`, and keep `OUT/report` at 10 bytes (`b0dcdef1`). With an existing `OUT/_` file, 7zz gives rc 255 and ours rc 1, and `_` is kept. Crafted `.` and `./` survive. The other dot names are the refusals listed above. |
| L3 | `CMD=e` with `d/`, `d/.`, `d` + `d/`, `a/d/`, `.`, `q/./`, `q/d` as directory, zero name; seeds `d=USERFILE` and `d/inner` | **Survived row for row.** `_` lands at `OUT/_` (both 7zz builds agree), and the user's `d` file or `d/inner` stays intact. Directory over file gives 7zz rc 2 and ours rc 1. |
| K1 | 7zz `-si` and renamed archives: `a.txt`, `a.foo`, `a.tar`, `ab.zip`, `tr.`, `z.7z.`, `.7z`, `..7z`, `...7z`, `x..7z`, `x...7z`, `x.zip`, `x.zip.7z`, `y.tar.gz`, `q`, `ab~`, `a.`, `a..`, `.hidden`, `.hid.7z`, `é.ü`, `p.TXT`, `-x.7z`, `_.7z`, `~.7z`; plus `-mhe`/`-p` he/pe | **Survived** on all 25 names, plus he/pe. `.7z` now gives `OUT/.7z~` at rc 0 for all three tools. |
| K1 volume suffixes | `.001`, `.0001`, `.00`, `.01`, `.7z.001`, `.zip.001`, `.z01` | **BROKEN (K1-R).** |
| `l` alias | `l precious_backup.7z` | **Survived:** both print `precious_backup`. For `.` and `./` members, ours prints `_` and 7zz prints the stored name. |
| K4 grid | `k4_{d,ds,dd,dir,dirthen}` with `SEED=d/p2=P2`, with and without `-y` | **Survived row for row.** `d/p2` is intact everywhere. A non-empty `d` gives 7zz rc 255 (rc 2 with `-y`) against ours rc 1. |
| K3 binding | 13 round-28 archives (`k3/*` and `k3/col/*`) with `-y` | **Survived:** all 13 are identical across the three tools. The two-`_` collision without `-y` is still the known pass-25 last-write-wins divergence. |
| K2 | `precious_backup.7z` with the alias as a non-empty directory, a file, an empty directory, and `s/inner`, with and without `-y` | **Survived:** nothing is lost and the commit's stated convention holds. |
| Standing rows | `ZFLEET_LANE=…/7zippy-p19 zfleet probe` | **Survived.** Receipt `/tmp/fleet-tools/DL/zfleet-DL-f697a08-1797776885.jsonl`, digest `84680be97dc9e636` (I recomputed it with `sha256sum` and it matches the `.sha`). Build `f697a08`, `binary_sha256` `23b407c343c7743a`, the same in `row_bins` and on disk. pristine130, exh ×3, patch512, comp16 (`DONE cases 645 runs 1290 bad 0`), props300 and fork are all `[0]`; a4 is `[23, 3, 3, 1760]` (`cases 2894 bad 1760`). These are identical to the standing `…1797776350` receipt (digest `9ee94d0218f9a2d6`, recomputed). |
| Re-derived number | `cd /tmp/r14 && python3 -I -u patch.py` (its `Z=` is the p19 binary) | **Survived:** `DONE 512 bad 0`. |

**Verdict: BROKEN.** M1 is a pre-existing write through a user's symlink or hard link, reaching outside `OUT` at rc 0 even when 7zz runs with `-y`. K1-R is the volume-suffix alias residue. L1, L2 and L3 as specified, K2, K3, K4 and the nine standing rows survive. I changed nothing in the repo; my scratch files are under `/tmp/rb29`.
