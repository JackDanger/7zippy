# Round-40 re-break: **BROKEN**, two classes

M1-P-14 (the parent-overlap model) survives every attack I tried. M1-P-15 fails in two places:
- **R40-B1, new this round:** `-f IDX` on a blank-name anti dir deletes the user's dir at the alias.
- **R40-B2, older but in the claimed class:** an anti dir whose name maps to the `_` placeholder (`.`, `./`, `x/.`, `x/`) still deletes the user's empty dir, on every route.

**Setup**
- **HEAD:** `3090da0`. The `fd05d5e` close receipt's source has zero `src` diff against HEAD.
- **Binary:** on-disk sha256 is `601e13b6a714ed5a…`, equal to the `binary_sha256` in `zfleet-DL-fd05d5e-1797880766.jsonl` and `/tmp/fleet-tools/DL/zfleet-DL-3090da0-1797882108.jsonl`.
- **Comparator:** "r39" is `53965e8`, built at `/tmp/rb40/x/pre`.
- **Oracles:** 7zz 23.01 and 25.01. Everything I made is in `/tmp/rb40`; every craft passes `7zz t` with `Everything is Ok`.

## R40-B1 (new in round 40): `-f` on a blank-name anti dir deletes the user's alias dir

The claim is that a blank-name anti dir "applies NOTHING on any route". The skip added in #245 sits in the two entry loops only. The new `-f` anti branch (`src/cli.rs:1769-1801`) calls `realize_anti_item` without checking for a blank name.

Craft: `al5/zz.7z`, member 7 is the blank anti dir. Seed: an empty `OUT/zz/`.

| build | result |
|---|---|
| 7zz 23 and 25, selecting `zz`, `*` or `zz*`, with and without `-y` | rc 0, **zz kept** |
| r39 `-f 7` | rc 1, zz kept (with the wrong `is a hardlink` wording) |
| **ours `-f 7`, x and e** | rc 0, prints `-  -> OUT/zz (removed)`, **zz gone** |

- This is the R39-B1 deletion again, now reached through the `-f` lane that round 40 opened.
- No file bytes are lost; a dir that 7zz keeps is deleted. That matches R39-B1's severity.

## R40-B2 (older than round 40): the dot-name twin of the blank-name exemption is missing

The new check is `name.is_empty() && is_dir`. But `safe_output_path` also sends `.`, `./`, `d/.`, `d/` and the flat zero-basename names to a placeholder (`OUT/_` or `OUT/d/_`). 7zz keeps an anti dir at those placeholders on every route; ours deletes it.

Crafts are `/tmp/rb40/c/D1..D4.7z` (the `hd.7z` anti dir `d` renamed) and `NS1`/`NS2.7z` (the no-streams `ns.7z`):

| craft, seed | 7zz 23/25, with and without `-y` | r39 | ours |
|---|---|---|---|
| D1 `.` and D2 `./`, seed `_/`, x and e | rc 0, `_` kept | deleted | rc 0, `- . -> OUT/_ (removed)`, **gone** |
| D3 `x/.` and D4 `x/`, seed `x/_/` (x) or `_/` (e) | kept | deleted | rc 0, **gone** |
| NS1 and NS2, no streams, x and e | kept | deleted | **gone** |
| D1 `-f 7`, D4 `-f 7` | kept | rc 1, kept | rc 0, **removed** |

- A non-empty `_/u` keeps silently at rc 0, matching 7zz.
- An anti **file** named `.` with a seeded `_=OLD` deletes `_`, matching 7zz's alias delete law.
- So this is exactly the R39-B1 law (7zz never applies an anti dir at an alias or placeholder) on names the round-40 fix doesn't cover.

## Survived (measured)

**M1-P-14, x and e, all four builds:**
- `fd` with `p=OLDP k`: 7zz rc 2 lands `{k, p/, p/a}`; ours rc 1 lands the same set with the per-entry line. Unseeded `fd` is clean on all four.
- `H5`, empty and seeded `p=OP`: rc 0, row-for-row with 7zz (r39 was rc 1 and lost `p/a`).
- The symlink twin keeps its intent-abort wording, byte-identical to r39 (`p` pointing to a dir inside OUT, or dangling, on `pl` and `fd`).
- On a plain archive, the L1 keep-going change lands the same tree as 7zz; only the wording changed.

**The prefix rule:**
- P1 (anti `p` with a member `pfoo`) and P1b (with `p.x/a`) are not treated as overlaps, and the seeds match.
- P4 (anti `z/x` under the file `z`), P5 (`a2/x` under the dir `a2`) and P6 (a real dir `q`, then an anti dir `q`, then `q/w`) all match.

**The reverse-same-path face** that #244 called unmeasurable: I built it from a stock `-u-` diff with an uncompressed header, renaming the real empty `e0` and a later anti to `x`. R1, R2 and R3 match 7zz with `-y`, which supports #244's state-based reading.

**Anti-on-anti on the same path:** P2 (two antis `d/f`) and P2d (two anti dirs `d`) match on x and e.

**Blank anti dir against user files and same-alias members:**
- `zz/` holding user files: kept on x and e, rc 0.
- A blank anti dir plus a file member at the same alias (`a/a.7z`, `zz2/zz.7z`), empty or seeded with a file or a dir: all match.

**`-f` anti faces** (ours `-f IDX` against 7zz's name selection):
- These match: the flat `e d/f` delete, `d` as a file kept, `d/f` deleted, an empty anti dir removed, a non-empty dir giving the K4 line, a dangling link, a fifo, a symlinked anti dir kept, and a file behind an in-OUT link deleted.
- The escape face is the recorded safer refusal, and the victim stays byte-exact.
- `-f` on an unrelated member deletes nothing (fd `-f 2`).
- The no-streams `r39b_d3 -f 0` keeps its boundary refusal.

**Regressions:**
- M1 grid against `/tmp/rb35/m1.out`: diff **0**.
- dmx: **375/375 OK**.
- K-grid: 267/267 identical to `kgrid35.out`, after re-running the seeded k3 groups and the row whose name contains a space.
- Cap band: diff 0.
- trail, rox, ro_lzma2, k4late, dfail: tree and log byte-identical to r39.
- Whole-tree differential, ours against r39:
  - 2682 faces at umask 022 and 2736 at 077 (the 077 pass also picked up the crafts I added while it ran).
  - The same 21 faces moved at both umasks, all on r40_H5, H5, al/q, al2/q and ns2/k.
  - Each moved face matches z23 = z25 on tree and rc.

**Standing rows, my own probe** (flock held, load 1.56 before and 2.74 after):
- Receipt: `/tmp/fleet-tools/DL/zfleet-DL-4fe7b6c-1797882418.jsonl`.
- Digest: **`cf3cf1002502b171`**, recomputed with sha256.
- `binary_sha256` is `601e13b6a714ed5a`, equal to the on-disk binary. The lane is at `4fe7b6c`, which is `3090da0` plus a study doc.
- pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.

## Boundary notes (older than round 40, not breaks)

- **`-f` on a directory entry writes a 0-byte file.** On `fd -f 0` with a seeded `p=OLDP`, and `hd -f 1` with a seeded `q=USER`, the user's file is **truncated to 0 bytes at rc 0** behind a `+` line. 7zz refuses (`Cannot create folder`) and keeps `USER`. r39 does the same, so it is outside the round-40 classes, but it breaks the L1 law on the `-f` route and costs bytes. I'd rank it the most urgent item for next round.
- **R4: two conventions collide.** The archive is a real `x`, then an anti `x`, then a real `x=K`. 7zz with `-y` lands everything at rc 0; ours refuses the whole run (`intra-run second write`) and lands nothing. Without `-y`, 7zz prompts at rc 255 on both R4 and R1. The intra-run law follows the no-`-y` face, while the anti laws follow `-y`. I first ranked R4 as a break and withdrew it after the no-`-y` run.
- **K4 under `e`.** On P4 with a seeded `z/x`, the whole run lands nothing under `e` but lands everything under `x`. It is the same in r39, and round 39 already recorded it as the older K4 convention.
- **In-place overwrite mode.** A seeded file overwritten in place keeps mode 666 where 7zz writes 644. It is the same in r39.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B1 isn't a harness artifact | direct runs of z23 and z25 with 3 selectors, with and without `-y`, plus r39 and ours | survived |
| B1 is new in round 40 | r39 `-f 7` keeps zz at rc 1; HEAD deletes it at rc 0 | survived |
| B2 isn't a `-y` artifact | z23 and z25, with and without `-y`, keep `_` and `x/_` on D1–D3 | survived |
| B2 shows on every route | x, e, no-streams NS1/NS2, and `-f` | survived |
| R4 is a break | the no-`-y` 7zz face is also rc 255 | **refuted, downgraded to a boundary note** |
| the 21 moved faces are all fixes | each re-run against z23 and z25 with the same seeds | survived |
| the probe is for this binary | `binary_sha256` against `sha256sum`, and the digest recomputed | survived |

**Verdict: BROKEN.**
- **R40-B1:** `-f IDX` on a blank-name anti dir deletes the user's dir at the alias; this is new in round 40.
- **R40-B2:** an anti dir at the `.`/`./`/`d/.`/`d/` placeholder deletes the user's empty dir on every route; it is older, but it is the same R39-B1 law and the round-40 fix leaves it open.

I changed nothing in the repo: `git status` shows only the pre-existing `ddfix/` and `mp/`, and HEAD and the binary sha are unchanged.
