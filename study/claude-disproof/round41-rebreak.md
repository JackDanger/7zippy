# Round-41 re-break: **BROKEN**, one class (R41-B1), with a no-seed regression inside it

The `-f` dir-entry refusal holds, and so do all the faces #247 claimed. But the alias/placeholder helper encodes the wrong model of 7zz for directories, and on one plain archive it makes a no-seed extract that r40 got right come out wrong.

**Setup**
- **HEAD:** `fed68c1`, the same as `origin/main`. On-disk p19 binary sha256 is `e5d2e5a2bfe631b8…`, equal to `binary_sha256` in the close receipt `zfleet-DL-a293190-1797885123.jsonl`.
- **Comparator:** "r40" is `3090da0`, built at `/tmp/rb40/x/r40` (sha `fbc85d7d…`).
- **Oracles:** z23 is `/usr/local/bin/7zz`, z25 is `vendor/bin/7zz`. Every craft passes `7zz t` on both builds.
- **Tools:** `/tmp/rb41/bin/ren.py` renames members in an uncompressed header and fixes the size and CRC fields. `/tmp/rb41/bin/raw.sh` is the round-40 harness plus an r40 build option. Crafts are in `/tmp/rb41/c/`.

## R41-B1: 7zz drops the empty or `.` tail of a directory name, and ours maps it to `/_`

The helper assumes the anti dir `x/.` or `x/` lands on a `x/_` placeholder. 7zz instead drops the trailing empty or `.` part of a directory name and acts on `x` itself.

The round-40 D3/D4 faces only looked like a "keep" because the seed `x/_/` made `x` non-empty. With an empty `x` seeded, 7zz deletes it:

| craft (anti-dir name), seed `mkdir x` | z23 | z25 | r40 | r41 |
|---|---|---|---|---|
| D3 `x/.`, D4 `x/`, `x/./`, `x//.`, `x//`, `./x/` (x route) | rc0, **x deleted** | rc0, deleted | rc0, kept | rc0, **kept** |
| `./x` (control) | deleted | deleted | deleted | deleted |
| D3 without `-y` (`</dev/null`) | rc0, deleted | rc0, deleted | – | kept |
| D3/D4 selected by `x/.` or `x`, against ours `-f 7` | rc0, deleted | rc0, deleted | rc0, kept | rc0, **kept** |
| K_blank (anti `D3/.`), seed `mkdir D3` | deleted | deleted | kept | kept |
| `x\.` (7zz takes the backslash literally), seed dir `x\.` | deleted | deleted | kept | kept |

The deep-placeholder hunt (`p/.` where the same run created `p` earlier) confirms the order model is wrong. On S_a2dot and S_a2sl (a real empty dir `a2`, then the anti `a2/.` or `a2/`), with **no seed**, x route:
- z23 and z25: rc0, `a2` removed.
- r40 and ours: rc0, a stray `D./a2:755` is left behind.
- So ours creates `a2` and then skips the anti.

**The regression, a face that moved outside the claimed cells.** N_xdot and N_xsl are a real dir `x/.` (or `x/`) followed by the anti `x/.`, extracted with no seed:

| route | z23 = z25 | r40 | r41 |
|---|---|---|---|
| e | `a q w z` | `a q w z` (**matched**) | `_ a q w z` (**a stray `_` dir**) |
| x | `{}` (x deleted) | `{x}` | `{x, x/_}` |

r40 matched 7zz on the e route, and r41 now lands an extra dir. These are the only 12 faces that moved in the whole-tree differential (r41 vs r40, umask 022, **2898 faces, diff=12**), all on these two crafts, with seeds none, S and SDIR.

**Root cause, older than round 41.** Real directory entries hit the same mapping. R_xdot and R_xsl (a real dir `x/.` or `x/` and no anti):
- x route: 7zz lands `x`; r40 and r41 land `x` and `x/_`.
- e route: 7zz lands no `_`; ours lands `_`.

The K4 zero-basename rule (`d/`, `d/.` → `d/_`) is applied to directory entries in `safe_output_path` (`src/cli.rs:1276-1307`), and `alias_placeholder_anti_dir` (`src/cli.rs:1242-1252`) builds on that mapping.

**Severity.**
- No user file bytes are lost: ours keeps dirs that 7zz deletes, and lands stray empty dirs.
- It is in the claimed class: the helper's model ("the resolved destination is the placeholder") is wrong for 7zz on the D3/D4 names it claims to close.
- One no-seed face regressed from r40.

## Survived (measured)

**The claimed faces, on z23, z25 and ours:**
- D1 and D2 with seed `_/`, x and e: rc0, `_` kept.
- D3 and D4 with seed `x/_/`: kept.
- NS1 and NS2, x and e: `_` and `k` land, rc0.
- D1 with `_/u` keeps silently.
- D5 (anti file `.`, seed `_=OLD`) deletes `_` on every build.
- zz `-f 7` (x and e), D1 `-f 7` and D4 `-f 7`: rc0, the node is kept.
- fd `-f 0` with `p=OLDP`: rc1, `Cannot create folder … a file already exists`, OLDP byte-exact.
- The fd symlink twin gives the `errno=17 … is a symlink` face.

**The anti-FILE split is not over-applied.** F_xdot and F_xsl (an anti file `x/.` or `x/`), with seeds `x/_=OLD`, `x=OLD`, `x/` and `_=OLD`, on x and e: ours matches z23 and z25 on every cell.

**The `-f` dir entry** (`nest.7z -f 1`, p/k, against 7zz selecting `p/k`):
- Clear path: `p:755 p/k:750` on all builds.
- A pre-created `p/k` at 700 becomes 750 on all builds.
- Parent `p` at 000 or 600: 7zz rc2 `Cannot create folder`; ours rc1, same tree.
- `p/k` or `p` is a user file: kept byte-exact.
- Running it twice is idempotent (rc0 both times).

**No-streams hoist.** NS1 `-f 0`, `-f 5` and `-f 6` refuse first with the recorded wording, with no fs effect, the same as r40.

**Symlink escape.** With `x` (or `a2`) pointing to `../EXT` or to an in-OUT `s`, on D3 and S_a2dot: `EXT` is kept on all builds, so ours never escapes. The `a2` link face is the recorded rc1/rc2 intent split.

**K2 on the same run.** K_us (anti `.` plus a file `_`), K_ord (`x`, anti `x/.`, file `x/_`), K_q (anti `q` re-created later) and K_blank (anti `D3/.`; the `K_blank/_` cell is unchanged from r40): all match apart from the B1 cells.

**Regression grids:**
- dmx: **375/375 OK**, identical to `/tmp/rb40/g/dmx.out`.
- M1 grid (`m1run.sh`): **diff 0**.
- Cap band: **diff 0**.
- K-grid: I couldn't find its saved driver, so I rebuilt it from `kgrid.out`'s names and commands and ran it through `kk.sh` on r40 and on ours. Rows are identical, status column included (`l` 104, `x` 120). The seeded k3 groups were not reconstructed.

**Standing rows, my own probe** (flock held, stamp `HOLDER=rb41-rebreak PID=577617`, load 0.38 before and 2.12 after):
- Receipt: `/tmp/fleet-tools/DL/zfleet-DL-fed68c1-1797887159.jsonl`.
- Digest: **`955cd9d0171bb0f5`**, recomputed with sha256.
- `binary_sha256` is `e5d2e5a2bfe631b8`, equal to the on-disk binary.
- pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.

## Boundary notes (not breaks)

- **7zz `-y` on the `-f` dir-over-file face.** On fd with `p=OLDP`, selecting `p` and excluding `p/*`, 7zz keeps OLDP only when it prompts (rc255, or `-aos` rc2). Under `-y` or `-aoa` it **deletes OLDP** and still reports `Cannot create folder` at rc2. Ours keeps OLDP at rc1, the safer non-interactive refusal. The claim's wording "7zz refuses and keeps USER" holds only on the prompting face.
- **Selecting `.`.** On D1 with an empty pre-created `-oOUT`, both 7zz builds delete OUT itself at rc0. Ours keeps it, which is the right call.
- **The e-route anti dir.** 7zz never applies an anti dir under `e` (D3/D4/`x/./` with seed `x/` are kept on all builds), so B1 shows on the x and `-f` routes plus the e-route stray-`_` regression.

## Disproof rows

| claim | attack | result |
|---|---|---|
| B1 isn't a `-y` artifact | z23 and z25 run on D3 with `</dev/null` and no `-y` | survived: x is deleted, rc0 |
| B1 isn't a selection artifact | 7zz with `x/.`, `x` and `*`, against ours `-f 7` | survived |
| the crafts are valid | `7zz t` on both builds for every B1 and N/S craft | survived: Everything is Ok |
| the N_xdot e regression is real | a direct run outside the harness: 7zz and r40 land `a q w z`, r41 lands `_ a q w z` | survived |
| no regression outside the class | whole-tree differential against r40: only my 12 crafted faces moved; dmx, M1 and cap all at 0 | survived (the K-grid is a partial proxy) |
| the probe is for this binary | `binary_sha256` against `sha256sum`, and the digest recomputed | survived |

**Verdict: BROKEN.** **R41-B1**: an anti dir whose name ends in an empty or `.` segment (`x/.`, `x/`, `x/./`, `x//.`, `x//`, `./x/`, `x\.`) acts on `x` in 7zz, but ours skips it. The same-run case leaves dirs that 7zz removes, and the no-seed N_xdot/N_xsl e face regressed from r40 at rc0. The fix belongs in the zero-basename mapping for directory entries, not in another skip.

I changed nothing in the repo: `git status` shows only the pre-existing `ddfix/` and `mp/`, and HEAD and the binary are unchanged. All scratch work is in `/tmp/rb41`, and the r40 build is at `/tmp/rb40/x/r40`.
