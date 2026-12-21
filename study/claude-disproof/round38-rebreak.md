# Round-38 re-break: **BROKEN** — four anti-item classes. Two are new in round-38 code; two are older routes the "DELETE on both routes" claim covers.

Three of the round's claims survive: the zero-span law (M1-P-11 B1), the skip tail (B3), and the anti-FILE seed matrix. Every regression grid and every standing row also holds. The breaks are all in the anti class, on archives the round's matrix never tried: anti **directories**, an anti path that a landing member also uses, and the `-f` route.

**Setup**
- **HEAD:** `6e82987`, same as `origin/main`, with no successor commits.
- **Source:** `git diff 1e3c4f2 HEAD -- src Cargo.*` is empty.
- **Binary:** a fresh `cargo build --release` gives sha `b6ac784b8e346023…`. That equals the `binary_sha256` in the banked receipt `zfleet-DL-1e3c4f2-1797859075`.
- **Comparator:** "r37" is `d3b7ec5`, built from `git archive` into `/tmp/rb38/x/r37`, sha `c9a6d420…`.
- **Lister:** `/tmp/rb38/bin/raw.sh`, a copy of `/tmp/rb37/raw.sh` with the r37 build added as a column.
- **Fixtures:** all crafted by me with 7zz 23.01's own recipe, `7zz u base.7z -u- '-up0q3r2x2y2z1w2!diff.7z' '*'`. Copies are in `/tmp/rb38/f`.
- **Header patcher:** `/tmp/rb38/bin/patch.py` renames one name and recomputes the header CRCs. 7zz 23.01 lists every patched archive cleanly.

## R38-B1 (new in round 38, bytes lost): an anti item deletes a member that the same run lands

The streamed route opens every stream member's destination first. The anti branch then `unlinkat`s any destination whose path matches, and the member's bytes go into an inode that no longer has a name. The run still prints `+ <member>` and exits rc 0.

**Natural face, `mv.7z`.** This is a stock 7zz `-u-` diff after `d/f` moved to `x/f`. Its entries are `x`, `d/f`(Anti), `d`(Anti), `k`, `x/f`.

| `e mv.7z`, OUT empty | landed |
|---|---|
| z23 rc 0 and z25 rc 0 | `f=NEWF k x/` |
| r37 rc 0 | `d/ f=<0 bytes> k x/` (already wrong: truncated) |
| **ours rc 0** | **`d/ k x/`, member f is gone** |

Ours' stdout on that run:
```
  - d/f -> O/f (removed)
  + d -> O/d/ (dir)
  + k -> O/k
  + x/f -> O/f          <- false landing
```

strace confirms the order: `openat("O/f", O_WRONLY|O_CREAT)=4` from the pre-create, then `unlinkat("O/f")`, then `write(1,"  + x/f -> O/f")`.

**Same-path faces** (my header patches of the 7zz diff `zn.7z`):

| archive | 7zz 23/25 | ours |
|---|---|---|
| `dupz.7z`: Anti `z`, then `z` | rc 0, `z=Z` lands | rc 0, z is absent |
| `dupa.7z`: Anti `a`, then `a` | rc 0, `a=A2` lands | rc 0, a is absent |

**Zero-name alias** (the K2 lane). The anti name in `zn.7z` is blanked, then the archive is copied to `k2/z.7z` or `k2/a.7z`. 7zz lands every member. Ours prints `-  -> O/z (removed)`, then `+ z -> O/z`, and ends rc 0 with z deleted (a.7z: a deleted). So the K2 collision guard does not fire when the zero-name member is an anti item.

## R38-B2 (new in round 38, user data deleted): an anti DIRECTORY on the no-streams route deletes whatever node sits at its path

In `realize_anti_item`, the test `md.is_symlink() || !md.is_dir()` sends a non-directory destination to `remove_file`. 7zz only ever removes a directory there.

The fixture is `d3.7z`, an anti-only archive with `d/e/g`, `d/f`, `y`, and the dirs `d/e` and `d`:

| seed | 7zz 23 and 25 | r37 | ours |
|---|---|---|---|
| `d` is a regular file `DFILE` (x and e) | rc 0, **DFILE kept** | kept | rc 0, **DFILE deleted** (`- d -> O/d (removed)`) |
| `d/` holds a regular file `d/e`=EF | rc 0, both kept | kept | rc 0, **EF deleted, then d removed** |
| `d` is a symlink to the in-OUT dir `real` | rc 0, link kept | kept | rc 0, link deleted |
| `d/` holds an extra `d/x` | rc 0, silent `Everything is Ok` | rc 0 | **rc 1** with `Cannot delete output folder : Directory not empty` |

The last row moves no bytes: the landed set is identical. Only the rc and the error line diverge, and it is the anti dir, not the anti file, so the canned K4 face does not apply there.

## R38-B3 (older, but claimed this round): on the streamed route, anti directories are created and never removed

Anti dir entries skip the new anti branch. They go through the dir pre-pass and the dir-create pass instead, printing `+ d -> O/d/ (dir)`.

| `diff.7z` (anti `d/e`, `d`, `a2/b`), x | 7zz 23 and 25 | r37 and ours |
|---|---|---|
| empty OUT | `a a2/ z` | **creates `d/ d/e/ a2/b/`** |
| full base seed | the dirs removed | dirs stay |
| `d` is a file | rc 0, d kept | **rc 1**, `Cannot create folder : OUT/d : a file already exists` |
| `e` mode, empty OUT | creates nothing extra | creates `b/ d/ e/` |

This contradicts "an anti-item is a DELETE on both routes": the no-streams route does delete anti dirs, the streamed route never does.

## R38-B4 (older; the third route, which the prompt asked about): `-f IDX` on an anti member writes a file instead of deleting

`diffy.7z` has members y(Anti), z, a. `-f 0` against `7zz x arc y`:

| seed y | 7zz | r37 and ours |
|---|---|---|
| absent | rc 0, nothing | rc 0, **creates a 0-byte y** |
| OLDY | rc 0, deleted | rc 0, **y truncated to 0 bytes** |
| symlink to VIC | rc 0, link deleted | rc 1, link law |
| empty dir | rc 0, removed | rc 1, worded `is a hardlink` (the wrong kind) |

`-f` on any no-streams archive (`r38_anti_only`, `d3`) returns rc 1 with `invalid header: archive has no main-streams info`. 7zz returns rc 0 with the delete.

## Survived (measured)

**B1, the zero-span law.** On r38_zb (byte-identical to `/tmp/rb37/zb.7z`), x and e:
- w0 as a symlink to VIC, as a hardlink to VIC, or as a dangling link: ours rc 1 with the honest `Cannot replace OUT/w0 : the destination is a symlink` (or `… hardlink`) line, no `+ w0` line, and VIC still `VICTIM` with nlink 1.
- w0 as a fifo, a socket, or a 444 file in a writable dir: rc 0 and replaced, identical to 7zz and r37, so #237's faces did not move.
- z lands, but its `+ z` line is never printed before the abort. That's a diagnostic note, not a break.

**B3, the skip tail.**
- emp2 (555/444 plus z as a symlink): stdout `+ w2`, `+ zz`, `+ f`; stderr `Cannot create OUT/ro/y : … Permission denied … skipped`, then the link-law line, rc 1. r37 printed only the law line.
- n_symlinkdir: the same composition.
- The K4 anti skip composes with a later link law: `diffy` with y as a non-empty dir and z as a symlink gives both lines.
- Ordering (note only, no bytes move): 7zz prints `ERROR: Cannot delete output file …` inline. Ours prints the `+` lines live and composes the stderr block at the end.

**The anti-FILE matrix.** 12 seeds × x/e × the streamed route (`diffy`) and the no-streams route (`r38_anti_only`), all identical to 7zz 23 and 25 (their rc 2 ↔ ours rc 1). The seeds:
- absent, OLDY 644, 444 in a writable dir, fifo, socket
- symlink to VIC, hardlink to VIC (VIC stays `VICTIM`), symlink to a dir, dangling link
- empty dir
- non-empty dir: K4, with a and z landing
- a 555 parent: OLDY kept, rc 1 vs their rc 2

**Files: N parity.** `d3`: 7zz prints `Folders: 2 Files: 3`; ours prints `Extracted 5`. The anti-only absent and present faces both give 1 for both tools.

**Regressions, ours vs r37 `d3b7ec5`:**
- Whole-tree differential: **2352 faces** at umask 022 and at 077. The only diffs are the 6 `r38_anti` faces per umask: y is no longer created, which matches 7zz.
- M1 grid: `diff /tmp/rb35/m1.out m1_new.out` gives **0** lines.
- K-grid: 269 rows, new and pre identical; the 212 g28+g77 rows are identical to `kg36.out`.
- Cap band: identical to `cap36.out`.
- dmx: **375/375 OK**, new and pre identical.

**Standing rows, my own probe.** Receipt `/tmp/fleet-tools/DL/zfleet-DL-6e82987-1797862272.jsonl`, digest **`ffa7ed1d0146323f`** (recomputed with sha256 and it matches). Its `binary_sha256` is `b6ac784b8e346023`, which matches the on-disk p19 binary. pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.

## Boundary notes (not breaks)

- **Anti through an escaping parent link.** With d pointing to an outside dir, `d3`/`diff.7z` under 7zz 23/25 **delete the outside files** (`vd/f`, `vd/e/g`, `vd/e`) and keep the link. Ours refuses rc 1 and leaves the outside dir intact. That's safer. But the wording, `Cannot write … (7zz prompts for the replace…)`, is wrong for a delete: 7zz neither writes nor prompts there.
- **In-OUT parent link** (`d` pointing to `real`): both tools delete `real/f`, `real/e/g` and `real/e`; ours also deletes the link (B2).
- **Mode note:** on an existing file, ours writes in place (seed mode 666 kept), while 7zz writes a new inode at 644. r37 behaves the same, so this predates the round.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B1 isn't a harness artifact | strace of a direct `e mv.7z` (openat, then unlinkat, then the `+ x/f` print), and 7zz 25 lands NEWF in the same harness | survived |
| B2 isn't 7zz-version-specific | 23.01 and 25.01 both keep DFILE in x and e; r37 keeps it too, so round 38 introduced it | survived |
| the fixtures are honest | every fixture regenerated with 7zz's `-u-` recipe; the patched ones pass `7zz l -slt` with the expected Anti flags | survived |
| the grids use this binary | new and pre runs use the stated paths; m1 and kg match their goldens | survived |
| the probe is for this binary | `binary_sha256` vs `sha256sum`, and the digest recomputed | survived |

**Verdict: BROKEN.**
- **R38-B1:** an anti item unlinks a member's pre-created destination, so the member is lost at rc 0 behind a false `+` line. It reproduces on a stock 7zz `-u-` diff under `e`.
- **R38-B2:** an anti directory on the no-streams route deletes the user's file or symlink, which 7zz keeps.
- **R38-B3:** on the streamed route, anti directories are created and never removed.
- **R38-B4:** `-f IDX` on an anti member writes or truncates a file instead of deleting it.

I changed nothing in the repo. The probe rebuilt the release binary in place, and the sha came out the same.
