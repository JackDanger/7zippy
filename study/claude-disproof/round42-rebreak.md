# Round-42 re-break: **BROKEN**, two classes (R42-B1, R42-B2)

All the moved faces are inside the round-42 class, and the standing rows are clean. But the normalization runs before the flatten on the `e` route, and dir names with no real component fall outside the root alias skip. Each of these produces measured divergences from both 7zz builds, including faces that r41 got right. Two of the round-41 crafts (K_ord and A_qS/A_qS.) and the committed fixture `r42_D3` are affected.

**Setup**
- **HEAD:** `7739919`. The on-disk p19 binary sha256 is `388ab7f5cbdc4e78`. That equals `binary_sha256` in the close receipt `zfleet-DL-b65e390-1797892580.jsonl`, whose sha256 prefix `8a28fa992fe8d2f3` equals its printed digest. src/ is identical between b65e390 and HEAD.
- **Comparator:** "r41" is `fed68c1`, built at `/tmp/rb40/x/r41b` (sha `a8de33eb…`).
- **Oracles:** z23 is `/usr/local/bin/7zz` 23.01, z25 is `vendor/bin/7zz` 25.01.
- **Crafts:** `/tmp/rb42/c/`, made with `ren.py` from N_xdot. Every craft passes `7zz t` on both builds.
- **Harness:** `/tmp/rb42/raw.sh`, which is `raw.sh` plus an r41 option.

## R42-B1: on the `e` route, 7zz flattens before it normalizes; ours normalizes first, then flattens

On `e`, 7zz takes the last component of a dir name. For `x/.` or `x/` that is empty, so both a real and an anti entry act on nothing. A plain anti `x` on `e` does delete `x` in 7zz (E_x / E_dx). Ours normalizes `x/.` to `x` and then acts on `x`.

Direct runs (`7zz e -y` against ours `e`, no harness):

| face | z23 | z25 | r41 | ours |
|---|---|---|---|---|
| **K_ord** (`x`, anti `x/.`, file `x/_`), no seed | `_ q/ w x/ z` | same | same | `_ q/ w z`: **x deleted** |
| **A_qS** / **A_qS.** (real dir `q`, anti `q/` or `q/.`), no seed | `a a2/ q/ w z` | same | same | **q deleted** |
| **r42_D3** (the committed fixture), seed `mkdir x` | `x/` kept | kept | kept | **user's empty x deleted** |
| A_xS.S / A_xSS, seed `mkdir x` | kept | kept | kept | **deleted** |
| r42_D3 `-f 7`, seed `mkdir x`, e route | kept | kept | kept | **deleted** |
| T_tw / T_tw2 / T_tw3, e route | `x` kept or landed | same | same | x deleted |

- K_ord was a claimed-closed face in round 41 ("K2 on the same run… all match"). It is a face from the 31..41 set that moved and is now wrong.
- The real-dir half of the same root cause is on R_xdot and R_xsl, `e` route, no seed:
  - z23 and z25: `{}`.
  - r41: a stray `_`.
  - ours: a stray **`D x`**.
  
  The commit's claim that "the e route lands nothing for the empty-tail dir entries" holds only on N_xdot, where the anti hides the stray.
- Knock-on faces from the same cause, `e` route, measured in `k.out` and `f.out`:
  - KZ3: an extra `x` dir lands.
  - KX: rc moves 0 → 1 with "Cannot create folder OUT/x".
  - R_xdot `-f 0` with `x=OLD`: rc 1, where 7zz is at rc 0.
- **Severity:** a user's empty dir is deleted, and so are run-created dirs that 7zz keeps. All of it is at rc 0, on the shipped fixture and on prior-round crafts.

## R42-B2: dir names with no real component (`./.`, `.//`, `././.`) ride the `_` node without the alias skip

`alias_placeholder_anti_dir` covers only `""`, `.` and `./`. Any other all-dot or all-slash dir name maps to `_` through `parts.is_empty()` and is then realized there.

| craft | seed | z23 = z25 | r41 | ours |
|---|---|---|---|---|
| Z_dsd / Z_dss / Z_ddd (real dir), x route | none | no `_` | no `_` (**matched**) | **stray `D _`** |
| ZA_dsd / ZA_dss (anti `./.` or `.//`), x **and** e | `mkdir _` | `_` kept | kept | **user's `_` deleted** |
| Z_dsd, x route | `_=OLD` (file) | rc0 | rc0 | **rc1** "Cannot create folder OUT/_" |
| KZ (real dir `./.` plus file `_`), x route | `_=OLD` | rc0 | rc0 | **rc1** |
| Z_dsd, x route | `mkdir _` at 777 | 777 | 777 | **chmod to 755** |

- This is the "name that normalizes away" edge in the brief: theirs lands nothing and ours lands `_`. The non-empty `_/u` seed is kept on every build.

## Pre-existing (identical on r41, not counted as round-42 breaks)

- **Real root dir `.`, `./` and `""` (Z_d, Z_dot, Z_e):** 7zz lands nothing on x or e. Ours lands a stray `_` (or the alias dir). The anti twins ZR_d and ZR_dot match on every seed, so the D1/D2 alias re-verify **survived**.
- **Leading-slash dir and file names (`/`, `//`, `/.`, `/x`, `//x/.`):** 7zz strips the slash and extracts everything at rc0. Ours refuses the whole run at rc 1 with `unsafe path`, and on x nothing lands. Same on r41.
- **`a///b` (M3), and every real dir `a/…` next to the file member `a`:** 7zz reports rc 2 and continues. Ours stops at rc 1, and q/w and z are lost. This is the K4 split the commit already records as a boundary note.

## Survived (measured)

- **The claimed x-route faces, ours = z23 = z25:**
  - S_a2dot, N_xdot, N_xsl, R_xdot, B_bs, B_bsdot, B_bsu, A_xS.S, A_xSS, A_xSS., A_.Sx, A_.SxS, F_xdot and F_xsl, with seeds none, `mkdir x` and `mkdir x\.`.
  - M3A, M3B and M3C (`a///b`, `a//./b//`, `a/./b/.`) collapse to `a/b`, with no stray at any level. M3B and M3C were r41 divergences that are now fixed.
- **Twin `x` (normalized) plus real `x/_`:** T_tw, T_tw3 and T_tw4 on x match on every seed. The e-route rows fall under B1.
- **`-f` on a normalized dir entry whose fell is a user file:**
  - r42_D3 `-f 7` (against 7zz selecting `x/.` and `x`) with `x=OLD`: OLD byte-exact, rc0 on all builds.
  - With `mkdir x` on x: deleted, which matches.
  - Non-empty x: kept.
  - Symlink x: the link is kept and EXT is untouched.
  - R_xdot `-f 0` with `x=OLD` on x: ours rc 1 against 7zz rc 2, OLD kept. This is the standing split.
- **K2 guard:** KZ2 and KX2 trees match apart from the standing 666/644 mode rows, and the guard never fires on a normalized dir name (it is file-only).
- **Regression grids:**
  - dmx: **375/375 OK**, identical to `/tmp/rb41/dmx.out`.
  - M1 (`m1run.sh`): **diff 0** against `/tmp/rb41/m1.out`.
  - Cap band: **diff 0**.
  - The K-grid was not re-run.
- **Whole-tree differential (ours vs r41, umask 022):** **3180 faces, diff = 120.**
  - Every moved face is on a dot/empty-component dir-name archive: 24 on the r42 fixtures, 57 on the rb41 crafts, 39 on my crafts.
  - **Zero** moved faces in the rb28..rb40 corpora.
  - Spot-verified against both builds: the moved A_qS, A_qS. and K_ord `e` faces are the B1 regressions. The A_abdot faces are the pre-existing rc-split.
- **Standing rows, my own probe:**
  - Receipt: `/tmp/fleet-tools/DL/zfleet-DL-7739919-1797894390.jsonl`.
  - Digest: **`874a6c5255624f2c`**, recomputed with sha256.
  - `binary_sha256` is `388ab7f5cbdc4e78`, equal to `sha256sum` of the on-disk binary.
  - pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.
  - Lock: correctness probe only, with no timed window. The stamp I read was the stale `HOLDER=rb41-rebreak PID=577617`.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B1 isn't a harness artifact | a direct `7zz e -y` / `ours e` loop on K_ord, A_qS and r42_D3 for all four builds | survived: ours alone drops `x` / `q` |
| B1 isn't a `-y` artifact | z23 run on the Z crafts with `</dev/null` and no `-y` | survived: same trees |
| B1 is caused by the dir name, not by a generic e-route anti mismatch | the plain anti `x` and `./x` controls (E_x, E_dx) on e | survived: those match (7zz deletes too) |
| B2 is new in round 42 | r41 on Z_dsd, Z_dss, Z_ddd and ZA_dsd with `mkdir _` | survived: r41 matched 7zz, ours moved |
| the crafts are valid | `7zz t` on both builds for all 39 crafts | survived: Everything is Ok |
| no regression outside the class | the differential, dmx, M1 and cap | survived: moves only within the dot/empty-component classes |
| the probe is for this binary | `binary_sha256` against `sha256sum`, and the digest recomputed | survived |

**Verdict: BROKEN.**
- **R42-B1:** on the `e` route (and `e -f`), a dir entry whose name ends in empty or `.` components acts on the normalized parent. 7zz flattens first and acts on nothing. Ours deletes user empty dirs and run-created dirs that 7zz keeps, at rc0. This hits the committed `r42_D3` fixture and the round-41 K_ord and A_qS faces, which r41 matched, and it also lands a stray `x` on R_xdot `e`.
- **R42-B2:** a dir entry with no real component other than the root `.`, `./` or `""` (`./.`, `.//`, `././.`) lands a stray `_` where r41 matched 7zz. The anti form deletes the user's `_` dir, and the user-file `_` faces move from rc 0 to rc 1.

I changed nothing in the repo: `git status` shows only the pre-existing `ddfix/` and `mp/`, and HEAD and the binary are unchanged. All scratch work is in `/tmp/rb42`, and the r41 build is at `/tmp/rb40/x/r41b`.
