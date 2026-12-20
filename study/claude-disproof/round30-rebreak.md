# Round-30 re-break at 5a0fc3c: **BROKEN**

Round 30's headline holds: ours no longer writes through a link that sits exactly at a member's path. Two classes break it. A user symlink one level up, at a parent directory, still lets ours overwrite a file outside OUT at rc 0 without `-y`. And K1-R's volume-suffix rule doesn't match 7zz's: it regresses two faces that were already correct and loses a member's bytes at rc 0. The dir-safety laws and all nine standing rows survive.

**Setup.**
- **Binary:** `p19/target/release/7zippy`, sha256 `c31cbc45f933bdaf`. That exactly matches the `binary_sha256` in `zfleet-DL-fc5f94d-1797782707.jsonl`, whose digest re-hashes to `28514dcb2db0804a`.
- **Oracles:** 7zz 23.01 at `/usr/local/bin/7zz` and 25.01 at `7zippy/vendor/bin/7zz`.
- **Harness:** `/tmp/rb30/bin/face.sh` (round 29's, unchanged). Each face gets a fresh OUT seeded with `precious.txt` and `sub/p2`, stdin is `/dev/null`, `ZARGS=-y` goes to 7zz only, and each tool gets its own outside target dir `/tmp/rb30/os/<face>/<tool>`.

## Break classes

**M1-P: a symlink at a parent directory still writes through to a file outside OUT (rc 0, no `-y`).** `refuse_stale_link_dest` (`src/cli.rs:1117`) and the `FdPool::get_or_open` guard (`src/read.rs:1953`) only check the final path. When an earlier path component is a user symlink, `create_dir_all` and the open follow it.

| Face (`bin/m1c.sh`, `m1e.sh`) | 7zz 23 / 25, no `-y` | 7zz `-y` | ours |
|---|---|---|---|
| `OUT/d -> os/<t>/` holding `f=VICTIM`; member `d/f` (`fonly.7z`) | rc 255, `f=VICTIM` | rc 0, `f=inner` | **rc 0, `+ d/f -> OUT/d/f`, `f=inner`** |
| same idea on the streamed solid route (`solid.7z`, member `d/v`, `v=VICTIM`) | rc 255, `v=VICTIM` | rc 0, overwritten | **rc 0, `v` overwritten with 27 019 bytes** |
| ea9c9d7 binary (`/tmp/rb28/...`) on `fonly.7z` | | | rc 0, `f=inner` (so this predates the round) |

Ours matches 7zz's `-y` behaviour here, but it does so without being asked. Related context: ours also overwrites a plain regular file at `OUT/lnk` with no prompt (rc 0, where 7zz gives rc 255). That clashes with the round's own "ours refuses non-interactively" convention.

**M1-A: the `a` write face follows links (boundary, predates the round, not an extraction face).** Script: `bin/m1f.sh`.
- `7zippy a out.7z ../in.txt` where `out.7z` is a symlink to an outside `victim`: ours gives rc 0, and the victim becomes a 96-byte 7z file. Both 7zz builds give rc 2 ("Cannot open the file as [7z] archive") and leave `VICTIM` intact.
- Same with a dangling `dang.7z` link: ours gives rc 0 and creates `os/newarc` outside. 7zz gives rc 2 ("errno=17 : File exists").
- The cause is ours' create-and-truncate policy for `a`; it truncates a plain non-archive `.7z` too, where 7zz refuses with rc 2.

**K1-R: the volume rule is wrong (regressions, plus rc-0 data loss).** Grid: `bin/k1.sh`, with `ms.7z` (members `''`=`zero` and `s`=`named`) copied under each name.

7zz's measured rule: it strips the numeric suffix only when it is a first-volume index, meaning at least 2 digits with value 0 or 1, at any width. `.zNN` with NN ≥ 01 is a split-open that fails at rc 2. Ours strips any 1–4-digit suffix and nothing at 5 or more digits.

- **Regressions against f697a08.** I built that binary from `git archive` into `/tmp/rb30/f697tgt` and ran 1 416 faces ours-new vs ours-old (`bin/oo.sh`). The only changes are K1 volume names, and two of them used to be right:
  - `a.002`: 7zz and old ours give `a`; new ours gives `a~`.
  - `b.7z.002`: 7zz and old ours give `b.7z`; new ours gives `b`.
  - Both archives were already in round 29's `k1b` corpus.
- **Wrong name at rc 0, still landing:**

  | archive | 7zz 23 / 25 | ours |
  |---|---|---|
  | `a.02`, `a.10`, `a.99`, `a.0`, `a.1`, `a.0002`, `a.010` | `a` | `a~` |
  | `a.00001`, `a.000001`, `a.001.001` | `a~` | `a` |
  | `a.z00`, `a.z1` | `a` | `a~` |
  | `a.7z.002` | `a.7z` | `a` |
  | `c.zip.002` | `c.zip` | `c` |
  | `a.7z.0` | `a.7z` | `a` |
  | `a b.002` | `a b` | `a b~` |
  | `.001` | `.001~~` | `_` |

- **Member data loss at rc 0:**
  - `s.00001`: 7zz lands `s~`=`zero` and `s`=`named`. Ours prints `+  -> OUT/s` then `+ s -> OUT/s`, leaving only `s`=`named`. The zero-name member's bytes are gone.
  - `s.7z.0`: the same loss (7zz lands `s.7z` and `s`; ours only `s`).
  - The reverse case: `s.002`, `s.1` and `s.z1` make 7zz stop at rc 255 on the collision, while ours lands both members at rc 0.
- **Sloppy acceptance at the `.z` boundary.** `a.z01`, `a.z02`, `a.z99`, `a.z100`, `a.Z01`, `a.zip.z01` and `a.7z.z01` all give 7zz rc 2 with no OUT created. Ours gives rc 0 and lands `a~` or `a`. So the alias law overreaches here.
- **The documented residual is misstated.** STATUS.md and the test comment say 7zz "writes nothing at rc 0" on `a.z01`. Both builds measure **rc 2**.

## Claims that survived

| Claim | Attack | Result |
|---|---|---|
| M1 headline | `bin/m1run.sh`: sym, dangling and hard links, `e`-mode sym and hard, cwd mode, each with and without `-y` (12 faces) | **Survived.** Without `-y`, 7zz gives rc 255 and ours rc 1 ("Cannot replace OUT/lnk : the destination is a symlink/hardlink"). With `-y`, 7zz replaces the link at rc 0 and ours still refuses at rc 1; that is the stated no-prompt convention, not a loss. All 36 outside targets stay `TGT`. |
| M1 dangling, `x` without `-y` | `dangle` face | **Survived.** Ours rc 1, the link is untouched, and no `newfile` appears outside. |
| M1, the other landing sites | solid streamed route (`sol-sym`, `sol-hard`); empty entry (`empty_lnk.7z`, size 0); `x -f 0` over sym, hard and dangling links (`bin/m1g.sh`) | **Survived.** All refuse at rc 1, and `tfile=TGT` with no `newfile` everywhere. |
| Link boundary | a link inside OUT (`a -> precious.txt`); a self-loop at the alias (`mn -> mn`, `mn.7z`); a symlink at the alias (`ms`) and at the named member (`s`) | **Survived.** No write-through anywhere. The alias case refuses with "a file already exists". |
| No regression from the dir checks | file over an empty dir, file over a full dir, `d` + `d/f` over an empty dir and over a dir with a subdir, `e`-mode file over a dir (`bin/m1d.sh`), each against both 7zz builds and old ours | **Survived** row for row. The full dir gives 7zz rc 2 vs ours rc 1, the same as before. |
| Dir-safety laws (pass 25–27 headlines: d-grid with p2 seeded, the dot basis at `_`, mn binding with `-y`, K2 live `OUT/s`) | `bin/oo.sh`: every rb28, rb29, rb30 and fixture archive × seeds {none, `s` file, `s/inner` dir} × {`x`, `e`}, ours-new vs ours-old | **Survived.** 1 416 faces; the 72 that differ are all K1 volume names. The 7zz-normalised differential (`bin/reg.sh`, 1 572 faces) shows only the known rc and permission divergences. |
| K1-R named faces | `a.001`, `v.0001`, `w.00`, `u.01`, `a.7z.001`, `c.zip.001`, `x.7z.001.7z`, `7z.001`, `a.7z.0001`, `a.tar.001`, `z.001`, `nzip` | **Survived** row for row with both builds (all rc 0). |
| Standing rows | `ZFLEET_LANE=…/7zippy-p19 python3 -I 7zippy-disproof/scripts/fleet/zfleet probe --rows all` | **Survived.** Receipt `/tmp/fleet-tools/DL/zfleet-DL-5a0fc3c-1797784107.jsonl`, digest `e9ad66edc0cd0671` (I re-hashed it). Its `binary_sha256` `c31cbc45f933bdaf` equals `sha256sum` of the on-disk binary. pristine130, exh×3, patch512, comp16, props300 and fork are all 0, and a4 is `cases 2894 bad 1760`. |
| Re-derived number | `cd /tmp/r14 && python3 -I -u patch.py` | `DONE 512 bad 0`, which matches the receipt text. |

Tooling note: p19's own `scripts/fleet/zfleet` at 5a0fc3c still selects no rows with `--rows all`. It printed `rows: []` and wrote an empty receipt, `zfleet-DL-5a0fc3c-1797783930.jsonl`. The fix exists only in fc5f94d in the disproof lane, so an empty receipt from p19 should be treated as invalid, not as a clean run.

**Verdict: BROKEN.**
- **M1-P:** a parent-directory symlink overwrites a file outside OUT at rc 0 without `-y`. It predates this round, but it is a link face the "every write face" claim doesn't cover.
- **K1-R:** the volume rule doesn't match 7zz's. It regresses `a.002` and `b.7z.002`, picks the wrong name on more than a dozen names at rc 0, and loses a member's bytes on `s.00001` and `s.7z.0`. The `a.z01` residual misstates 7zz's rc.
- **Boundary note, M1-A:** `a` writes through a symlinked archive path. It predates the round and is outside extraction.

The headline M1 faces, the dir-safety laws and all nine standing rows survive. I changed nothing in the repo; `git status` is unchanged and the binary sha is the same after the probe's no-op build. Scratch files are under `/tmp/rb30`.
