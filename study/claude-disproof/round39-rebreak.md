# Round-39 re-break: **BROKEN**, two new anti classes plus one claim refuted on an older route

Most of the round holds. All four round-38 faces now match 7zz 23.01 and 25.01, and so do the new two-anti and pre-seeded crafts. Every regression grid and every standing row holds. The breaks are on three archive shapes the round's matrix never tried:
- an anti dir with a blank name (the zero-name alias lane);
- a stock 7zz `-u-` diff where a file was replaced by a directory;
- an anti file whose path is a parent of a member that lands later.

**Setup**
- **HEAD:** `9a22701`. The source matches `b654e6e`, the build the close receipt was taken on.
- **Binary:** `cargo build --release` gives sha256 `573ebd0457dc947c…`. That equals the `binary_sha256` in `zfleet-DL-b654e6e-1797870557.jsonl`.
- **Comparator:** "r38" is `3b33e46`, built into `/tmp/rb39/x/pre`.
- **Harness:** `/tmp/rb39/bin/raw.sh` (round 38's lister with an r38 column) and `/tmp/rb39/bin/names.py`. The old `patch.py` loops forever once the names block reaches 0x80 bytes, so `names.py` replaces it: it rewrites every name in an uncompressed header and fixes both CRCs. Every crafted archive passes `7zz t` with `Everything is Ok`.
- **Crafts:** all in `/tmp/rb39/{c2,h,n}`.

## R39-B1 (new in round 39): a blank-name anti dir deletes the empty dir at the archive-name alias

A member with a blank name gets the archive's base name as its path. For an anti **file**, 7zz applies that and deletes at the alias. For an anti **dir**, 7zz does nothing at the alias; ours removes whatever empty dir sits there. The craft is `hd.7z` with the anti dir `d` blanked (`Path = ''`, `Anti = +`, `Attributes = D`):

| face | 7zz 23 and 25 | r38 | ours |
|---|---|---|---|
| `al5/zz.7z`, user's empty `OUT/zz/` seeded, x and e | rc 0, **zz kept** | kept | rc 0, **zz gone**, prints `-  -> OUT/zz (removed)` |
| `al2/q.7z`, which also has a real dir entry `q`, x and e | rc 0, `q/` landed | `q/` landed | rc 0, **the run's own `q/` removed** |

- The rows were confirmed by direct runs on all four binaries, without the harness.
- The anti-**file** twin (`al4/q`) matches 7zz.
- The same deletion already happens on the no-streams route in r38 (`ns1/zz`, `ns2/k`). Round 39's change that applies anti dirs on the streamed route carried it there, which breaks "an anti item never deletes a member the same run lands".
- Severity: no file bytes are lost, but a dir node that 7zz keeps is deleted. That is the R38-B2 kind of break.

## R39-B2 (new in round 39, a member is lost): a stock diff-apply under `e` drops a member that r38 landed

The archive is `fd.7z`, produced with 7zz's own recipe:
- the base has a file `p` and a file `k`;
- the new tree has `k` and `p/a`;
- the diff's entries are `p`(dir), `p`(Anti), `k`, `p/a`.

The seed is the base's files, `p=OLDP` and `k`.

| `e fd.7z` | result |
|---|---|
| 7zz 23 and 25 | rc 2, `a=A` and `k` land |
| r38 | rc 1, **`a` lands** |
| **ours** | rc 1, **`a` is absent**: `Cannot create folder : OUT/p : a file already exists` |

The dir entry and the anti share `p`, so #241's collision sweep sends the archive to the collect path. There, the standing refusal for a dir entry over a file aborts the run before `p/a` lands. The streamed route used to land it first.

## R39-B3 (claim refuted; predates round 39): anti deletions do not run at entry position when the overlap is a parent path

#241's sweep matches exact destinations only. An anti `p` followed by a member `p/a` is not detected, so the member lands before the anti runs. The craft is `H5.7z`, which is `hd.7z` with the anti `y` renamed to `p` and the member `a` renamed to `p/a`.

| `x H5.7z` | 7zz 23 and 25 | r38 and ours |
|---|---|---|
| empty OUT | rc 0, clean | **rc 1**, a false line: `Cannot delete output folder : Directory not empty : OUT/p : the member is skipped` |
| user file `p=OP` | rc 0: p deleted, **`p/a=A` lands** | rc 1, `p` deleted **and `p/a` missing** |

The same thing shows on the stock `fd.7z` under `x` with the base seeded: 7zz lands `p/a` at rc 2, while r38 and ours lose it at rc 1.

## `-f IDX` (R38-B4): unchanged, not folded

- **The code:** the `-f` branch at `src/cli.rs:1753-1818` never checks `is_anti`.
- **Round-39 records:** #241's STATUS row says it was left alone. #242's STATUS row never mentions it, yet #242 says "Closes round-39".

| `diffy.7z -f 0` (y is Anti) vs `7zz x arc y` | 7zz | ours |
|---|---|---|
| y absent | rc 0, nothing | rc 0, **creates a 0-byte y** |
| y = OLDY | rc 0, deleted | rc 0, **truncated to 0 bytes** |
| y is a symlink to VIC | rc 0, link deleted | rc 1, link law (VIC intact) |
| y is an empty dir | rc 0, removed | rc 1, worded `is a hardlink` (the wrong kind) |

- On the no-streams archive `r39b_d3`, `-f 0` and `-f 2` refuse with `no main-streams info`, where 7zz deletes. No bytes are lost there.
- `-f 1` on a landing member after an anti (`diffy`, `dupz`) matches 7zz.
- **Ranking:** a boundary note. Theirs deletes the file anyway, so no bytes are lost relative to 7zz. But ours leaves a phantom 0-byte file, and a delete is reported as `+`.

## Survived (measured)

**M1-P-12 faces.** All match z23 and z25 under both x and e:
- `mv` on an empty OUT plus 8 seeds, including a user `d/f` (deleted, nothing more), `d` as a file, `d/f` as a dir, and `x` pre-seeded;
- `dupz` and `dupa`;
- the `k2/z.7z` and `k2/a.7z` zero-name alias, empty and seeded: they land, and so does ours;
- the new two-antis-on-the-same-name crafts `zz` and `az` × 5 seeds, where r38 lost `z`.

The non-empty-dir-at-`z` face diverges (theirs lands `a` at rc 2, ours lands nothing at rc 1). It reproduces on a plain archive with no antis, so it is the older K4 convention, not a round-39 class.

**M1-P-13 faces.** `r39b_d3` and `r39b_diff` × 9 seeds × x and e all match both 7zz builds:
- DFILE kept;
- the stray `EF` and `d/x` kept silently at rc 0;
- no `d/` materialized on an empty OUT;
- the in-OUT `d→real` link kept with the files behind it deleted.

On the escape faces, ours refuses at rc 1 and the victims stay byte-exact, using a fresh victim dir per build. I first suspected the new "deletes the files behind the link" wording was false for an inner `d/e` link. I retracted that: with a victim at the path the link actually resolves to (`vd/g`), 7zz 23 does delete it.

**Regressions, ours vs r38 `3b33e46`.**
- M1 grid: diff **0** against `/tmp/rb35/m1.out` and against round 38's run.
- K-grid: 0. Cap band: 0. dmx: **375/375 OK**, new and r38 identical.
- Whole-tree differential: **2388 faces** at umask 022 and at 077, with 24 moved. All 24 are on `r39_mv`, `r39_dupa`, `r39_dupz` and `r39b_diff`, and each one matches z23 row-for-row.
- Spot checks: zb, the emp2 skip-tail composition, rox, ro_lzma2 and the trailing-data warning are all the same as r38.
- Accounting: ours' `Extracted N` equals 7zz's Folders + Files on `mv`, `r39b_diff` and `r39b_d3`. Ours' `removed` lines match the nodes that were actually removed.

**Standing rows, my own probe.**
- Receipt: `/tmp/fleet-tools/DL/zfleet-DL-9a22701-1797872211.jsonl`.
- Digest: **`a02354365abf5324`**. I recomputed it with sha256 and it matches.
- `binary_sha256` is `573ebd0457dc947c`, equal to the on-disk p19 binary.
- pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B1 isn't a harness artifact | direct runs of z23, z25, r38 and ours (z23/z25 keep zz, r38 keeps it, ours prints `- -> OUT/zz (removed)`); `7zz l -slt` shows `Anti=+`, `Attr=D`, a blank Path | survived |
| B2 is new in round 39 | direct `e fd.7z` with the r38 binary lands `a`, the HEAD binary doesn't; z25 lands `a` too | survived |
| B3 isn't fixture-only | it reproduces on the stock-recipe `fd.7z` under `x` (`p/a` lost at rc 1, theirs lands it at rc 2) | survived |
| the escape wording is false (my own early claim) | a victim placed at the path the link resolves to: z23 deletes it | **refuted, withdrawn** |
| the probe is for this binary | `binary_sha256` vs `sha256sum`, and the digest recomputed | survived |

**Verdict: BROKEN.**
- **R39-B1:** a blank-name anti dir deletes the empty dir at the alias, on the streamed route; this is new.
- **R39-B2:** a stock diff-apply under `e` loses a member that round 38 landed, through the collision-routed collect path.
- **R39-B3:** the entry-order claim fails for parent paths, and a member is lost at rc 1 where 7zz lands it at rc 0.
- **R38-B4 (`-f`):** still open and not folded; I rank it a boundary note.

I changed nothing in the repo. `git status` shows only the pre-existing `ddfix/` and `mp/` untracked dirs. The rebuild left the binary's sha unchanged. Everything I made is in `/tmp/rb39`.

A sonnet re-break of round 39 (`sonnet_disproof.sh`) was running at the same time, writing to `/tmp/sonnet-out/round39-rebreak.md`. I kept my scratch separate. The M1 helper does write to the shared `/tmp/rb30/os`, but my M1 diff came out 0.
