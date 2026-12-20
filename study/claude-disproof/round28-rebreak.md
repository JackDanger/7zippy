# Round-28 re-break at ea9c9d7: BROKEN (three data-loss classes, plus K1 residues)

The headline grids hold. K4's `d`, `d/` and `d/.` faces, K3's name-to-bytes binding, K2's live `OUT/s` directory, and all nine standing rows match their claims. But I found three ways ours still deletes or overwrites a user's file at rc 0, where both 7zz builds leave it intact, even with `-y`. Two of them work on archives that 7zz itself creates.

**Setup.** `origin/main` is still `ea9c9d7`. I cloned it into `/tmp/rb28/src`, with the sibling crates symlinked, and built it into `/tmp/rb28/target`. That binary's sha256 is `32b6e226…`, not the receipt's `f38a9e10…`, which is probably just embedded build paths. So I re-ran every finding on the receipt binary too, `p19/target/release/7zippy` (`f38a9e10cf02bba2`). The oracles were 7zz 23.01 (`/usr/local/bin/7zz`) and 25.01 (`7zippy/vendor/bin/7zz`). Each face runs in a fresh `OUT` seeded with `precious.txt` and `sub/p2` plus the face's own files, with stdin from `/dev/null`. The scripts are `/tmp/rb28/bin/face.sh` (`SEED=` for extra files, `ZARGS=-y` passed to 7zz only) and `craft.py` (Copy coder, plain header).

## Break classes

**L1. A directory entry deletes a user's file of the same name, rc 0. This is K4's "no rc 0 deletion" law, and it is still open.**

The file is `src/cli.rs:1229-1231`: when a directory member lands where a file already exists, the entry loop calls `std::fs::remove_file(&dest)`. I reproduced it with an ordinary 7zz-made archive:
```
mkdir -p real1/notes.txt; echo hi > real1/x; (cd real1 && 7zz a ../real_dirover.7z notes.txt x)
SEED="notes.txt=MY_NOTES" face.sh realdirover real_dirover.7z o
```
| | 7zz 23.01 / 25.01 (with and without `-y`) | ours (both binaries) |
|---|---|---|
| rc | 2, `ERROR: Cannot create folder : errno=17 : File exists : OUT/notes.txt` | **0** |
| `OUT/notes.txt` | user's 9-byte file intact (`103171b5`) | **deleted, now an empty directory** |

- With the crafted `precious.txt=@dir x=hi`, ours deletes the user's `precious.txt` at rc 0.
- A header-only archive (no streams) refuses safely, rc 1.
- The code dates from 2026-12-09, so it predates this round, but it falls squarely under the K4 claim.

**L2. A member named `.` or `./` now overwrites the user's `OUT/<archive-basename>` file, rc 0. This is a K1/K2 regression from #208.**

`safe_output_path` sends any member with no path segments (`mapped == 0`) to the basename alias. But the "Cannot replace … file already exists" guard only fires when `stored.is_empty()`. 7zz writes these members to `OUT/_`. 7zz creates such members itself:
```
printf hi | 7zz a -si. report.7z        # 7zz l -slt → "Path = ."
printf hi | 7zz a '-si./' rep2.7z      # → "Path = ./"
SEED="report=MY_REPORT" face.sh dotsi_report dotsi/report.7z o
```
| | 7zz 23.01 / 25.01 (with and without `-y`) | ours (both binaries) |
|---|---|---|
| rc | 0 | 0 |
| files | writes `OUT/_` = `hi`; `OUT/report` keeps its 10 bytes (`b0dcdef1`) | `+ . -> OUT/report`: **the user's file is now `hi`** |

`rep2.7z` and the crafted `n4`/`n5` give the same result. Before #208 this face hit the fixed name `OUT/s`. The basename alias moved the clobber; it did not close it. The code comment at `cli.rs:1002` says "the `.`/`./` … basis arrives at … `_`", which is not what the code does.

**L3. `e` mode skips the K4 `_` placeholder rule and overwrites a user's file, rc 0.**

The flatten branch (`cli.rs:972-974`, `out.push(rel.file_name()?)`) returns before the placeholder logic runs. `Path::file_name("d/")` and `file_name("d/.")` both return `"d"`.
```
CMD=e SEED="d=USERFILE" face.sh e2_k4_ds k4_ds.7z o      # member "d/" (and "d/." same)
```
- **7zz (both builds, with and without `-y`):** rc 0. It writes `OUT/_`, and `OUT/d` stays `USERFILE` (`a233a705`).
- **Ours (both binaries):** rc 0, `+ d/ -> OUT/d`, and **the user's file is now `hi`**.

If `OUT/d` is a non-empty directory instead, ours refuses at rc 1 where 7zz succeeds with `OUT/_`. That is a divergence, but nothing is lost.

**K1 is only closed for `.7z` suffixes.** 7zz strips the last extension, whatever it is. Ours only strips `.7z`, so these names all come out wrong at rc 0 (no data loss):

| archive | 7zz 23.01 / 25.01 | ours |
|---|---|---|
| `a.txt` / `a.foo` / `a.tar` | `OUT/a` | `OUT/a.txt~` etc. |
| `ab.zip` (7z inside) | `OUT/ab` | `OUT/ab.zip~` |
| `tr.` | `OUT/tr` | `OUT/tr.~` |
| `z.7z.` | `OUT/z.7z` | `OUT/z.7z.~` |
| `a.001` | `OUT/a~` | `OUT/a.001~` |
| `.7z` | rc 0, `OUT/.7z~` | rc 1, "a member owns this returned path" |
| `..7z` | rc 0, `OUT/_` | rc 1, same refusal |
| `...7z` | rc 0, `OUT/_` | rc 1, "Cannot delete output folder". Ours had computed `OUT/..`, which escapes the out dir; only the non-empty-directory refusal stopped it. |

Separately, `7zippy l precious_backup.7z` prints an empty name, while `7zz l` shows `precious_backup`. The `header.rs` comment says "the list shows the aliased name"; it doesn't.

## Claim-by-claim

| Claim | Attack | Result |
|---|---|---|
| K4 grid with `OUT/d/p2` seeded | `face.sh k4_{d,ds,dd,dir,dirthen}` | **Survived.** `d/`, `d/.` and the `d` directory entry followed by `d/` all write `OUT/d/_` at rc 0, with `p2` intact, matching both 7zz builds row for row. A plain-file `d` gets rc 1 from ours vs 255 from 7zz, with nothing deleted. |
| K4 `-y` on a non-empty directory | `ZARGS=-y face.sh k4_dy` | **Survived.** 7zz gives rc 2 with `Cannot delete output folder : errno=39 : Directory not empty : OUT/d`; ours gives rc 1 with the same wording family and deletes nothing. |
| K4 nested shapes | `a/b/`, `a/b/.`, `a/./`, `a//`, a file `a/b` over a non-empty directory, the `a` / `a/b` / `a/b/` chain | **Survived**, row for row. |
| K4 "no rc 0 deletion of user content" | a directory entry over a user file; `e` mode | **BROKEN** (L1, L3). |
| K1 basename alias | 7zz `-si` archives: precious_backup, data.tar, UP.7Z, x.7z.7z, noext, `....7z`, `q~`, `dots.7z.7Z`, plus `-mhe`/`-p` he/pe | Those cases **survived**. Non-`.7z` extensions and the dot names are **BROKEN** (table above). |
| K3 name binding | 7zz-made mn/m2/ms/m2s/c_one, and crafted cmn/cm2/cms/cm2s plus collision archives `col/mn.7z` and `col/rv.7z` | **Survived** against 7zz `-y`: every name/bytes pair matches and no member is lost. Without `-y`, the two-zero-name and alias-collision faces still give 7zz rc 255 (it keeps the first) vs ours rc 0 (last write wins). That is the pass-25 divergence, unchanged. |
| K2 live `OUT/s` | `SEED="s/inner=inner"` with precious_backup.7z, with and without `-y` | **Survived**: `OUT/s/inner` intact on every row. The alias as a non-empty directory refuses; the alias as a file refuses (it is not overwritten). |
| K2 alias as an empty directory | `SEED=precious_backup/` | Ours rc 0 replaces it; 7zz rc 255 without `-y`, and rc 0 with `-y`, the same as ours. This matches the convention the commit states. |
| `-mhe` with a zero name and `d/` | 7zz `-sid/ -mhe -psecret` | **Survived**: `OUT/d/_` written, `p2` intact. |
| Standing rows | `ZFLEET_LANE=…/7zippy-p19 zfleet probe`; receipt `/tmp/fleet-tools/DL/zfleet-DL-ea9c9d7-1797769889.jsonl`, digest `ebdc4e489fdd758d` (re-derived with sha256sum, matches its `.sha`) | **Survived.** Build `ea9c9d7`; `binary_sha256` is `f38a9e10cf02bba2`, the same on disk and in `row_bins`. pristine130, exh ×3, patch512, comp16 (`-mmt=1` craft; tail line `DONE cases 645 runs 1290 bad 0`), props300 and fork are all `[0]`; a4 is `[23, 3, 3, 1760]` (tail: `cases 2894 bad 1760`), the standing value. |
| Receipt digests | sha256sum over all 20 `.sha` files in `DL/` | **Survived**: all match, including `c2c478f5…`, `9e3f5a6f…` and `f0ebc355…`. |
| Layer tests | `cargo test --release -- k4_dir_member k3_null` | Both pass. Neither test covers L1–L3. |

## Disproof of my own findings
- **L1–L3 and the K1 residues:** re-run on the receipt binary `f38a9e10` as well as my own build. Same results (`realdirover_p19`, `dotsi_p19`, `e3`).
- **L1 and L2 are real-world:** both reproduce on archives created by 7zz itself, not only on crafted ones.
- **No newer merge:** `git fetch` shows `origin/main` is still `ea9c9d7`.

## Notes
- I changed nothing in the repo. `git status` in p19 still shows only `?? ddfix/ ?? mp/`.
- The zfleet probe's `cargo build` in p19 was a no-op: the binary sha is unchanged at `f38a9e10`.
- My probe added one receipt to `/tmp/fleet-tools/DL`. All my scratch work is in `/tmp/rb28`.

**Verdict: BROKEN.** The serious classes are L1 (a directory entry deletes a same-named user file at rc 0), L2 (a `.` or `./` member overwrites the user's `OUT/<basename>` file at rc 0) and L3 (`e` mode skips the `_` placeholder and overwrites a user file at rc 0). K1 is only partly closed: non-`.7z` extensions, a trailing `.`, and the `.7z`/`..7z` names are still wrong, and `l` shows an empty name. The K4 `d`/`d/`/`d/.`/nested grid, the K3 name binding (against 7zz `-y`), the K2 live `OUT/s` face, and all nine standing rows survived.
