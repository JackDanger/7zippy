# Round-27 re-break at fb2beba: BROKEN (four classes)

The headline recipe passes: `printf hi | 7zz a -si s.7z`, then `x` keeps `OUT` and its contents. But it passes only because the archive is called `s.7z`. The fix rests on a misread oracle, the parser shifts names whenever a member's name is empty, and the rmtree data-loss class is still open for any directory below `out_dir`. The tooling fixes (B3) were never landed. The standing battery is green.

**Setup.** I rebuilt fb2beba into `/tmp/rb27/target`. Its sha256 is `8455cbfa19bd1b63…`, the same as `p19/target/release/7zippy`. The oracles are 7zz 23.01 (`/usr/local/bin/7zz`) and 25.01 (`7zippy/vendor/bin/7zz`). Each face runs in a fresh `OUT` seeded with `precious.txt` and `sub/p2`. The scripts are `/tmp/rb27/bin/face.sh` and `craft.py` (Copy coder, plain header, any names).

## Break classes

**K1. The `s` name is wrong in general.** 7zz names a nameless member after the archive's basename; the `s` came from `s.7z`.

| archive | 7zz 23.01 / 25.01 | ours |
|---|---|---|
| `precious_backup.7z` | `OUT/precious_backup` | `OUT/s` |
| `data.tar.7z` | `OUT/data.tar` | `OUT/s` |
| `noext` | `OUT/noext~` | `OUT/s` |
| `-mhe` `he.7z` / `-p` `pe.7z` | `OUT/he` / `OUT/pe` | `OUT/s` |
| `.` or `./` | `OUT/_` | `OUT/s` |

`7zz l c_one.7z` also lists the member as `c_one`.

**K2. Data loss through the wrong name (new in #203).** I seeded `OUT/s/inner` and extracted `precious_backup.7z`:
- **7zz:** rc 0. It writes `OUT/precious_backup` and leaves `OUT/s/inner` untouched.
- **Ours:** rc 0. It `remove_dir_all`s the user's `OUT/s/` and writes a 2-byte file `OUT/s`.

With a seeded file `OUT/s` (`OLD`), 7zz leaves it alone and ours overwrites it. The belt in `remove_stale_member_dir` only guards `dest == out_dir`.

**K3. Empty names shift every later name onto the wrong member.** This is the multi-zero-name face, and it was not caught. The cause is in `src/container/header.rs:497`:
```rust
all_names.split('\x00').filter(|s| !s.is_empty())
```
- `mn.7z` = [`''`=zero, `'m n'`=named, `'mn'`=X]:
  - 7zz lists `mn`/4, `m n`/5, `mn`/1.
  - Ours lists `m n`/4, `mn`/5, `''`/1, so the wrong bytes go under real names.
- `m2.7z` = [`''`=one, `''`=two, `real`=R]: ours writes `OUT/real` = "one" (md5 `f97c5d29`) at rc 0. The real 1-byte `R` ends up in `OUT/s`.
- `ms.7z` / `mss.7z` (zero name plus a member literally named `s`): 7zz writes both `OUT/s`=named and `OUT/<base>`=zero, rc 0. Ours keeps one file and silently loses the other member, rc 0.
- Two zero names (`m2`, `m2s`): 7zz stops at the replace prompt (rc 255, input from `/dev/null`). Ours rc 0, overwriting silently.

**K4. The rmtree class is still open below `out_dir`.** It predates #203 but falls squarely under the B1 claim. With `OUT/sub/p2` seeded:

| member | 7zz | ours |
|---|---|---|
| `sub/` | rc 0, writes `OUT/sub/_`, `p2` intact | rc 0, `OUT/sub/` deleted, now a file |
| `sub/.` | same as above | same as above |
| `sub` | rc 255 at the prompt; with `-y` rc 2, "Cannot delete output folder … Directory not empty", `p2` intact | rc 0, `OUT/sub/` deleted |

7zz never deletes a non-empty directory. Ours calls `remove_dir_all` at four sites. `d/` and `d/.` show the same split: 7zz writes `OUT/d/_` and ours writes a file `d`. With a directory entry `d` followed by `d/`, ours reports "+ d/ -> OUT/d" and rc 0, but the 2 bytes are not written anywhere.

## Claim-by-claim

| Claim | Attack | Result |
|---|---|---|
| B1 recipe with `-oOUT` | `face.sh base s.7z o` | **Survived** as content plus rc. Mode differs: 7zz `0400`, ours `0664`. |
| B1 face without `-o` (cwd holds precious files) | `face.sh nocwd s.7z cwd` | **Survived**: rc 0/0/0, files intact. |
| "`e`-mode empty name refuses safely" | `CMD=e face.sh e1/e2` | Safe, but **diverges**: 7zz `e` gives rc 0 and `OUT/s`; ours gives rc 1, "unsafe path in archive: """. No receipted wording family covers it. |
| Multi-zero-name alias collision | `m2`/`ms`/`mss`/`m2s` | **BROKEN** (K3). |
| `-mhe` / wrong password | `he`/`pe` with `-psecret` and `-pwrong` | Nothing touched. Correct password lands on the wrong name (K1). Wrong password: rc 1 for ours vs **2** for both 7zz builds. |
| `-y` with a zero name | `face.sh clob … -y` | Ours: `unknown option: -y`, rc 1. |
| B3(a) sibling fingerprints | my probe header | **BROKEN**: jumpzippier, jumpzippy, lockzippy and pippyzippy all print `"rev": "?"`. They are not git repos, and `sibling_state` still does `head or "?"`. `zfleet` is byte-identical across 7zippy, -disproof and -p19 (md5 `07e5511a…`), last touched in #199. The banked `f0ebc355…` receipt shows the same four `?`. |
| Counts regex drops `bad_11_` digits | the regex run on `/tmp/e17/comp16_det13.out` | **BROKEN**: banks `[11, 11, 2]`, the `11`s coming from `bad_11_13_flip190_x.7z` and `bad_11_185_…`. A synthetic `"bad_11_13 … bad rows: 0"` gives `[11, 0]`. |
| `.md` lists only the `--rows` rows | `zfleet probe --rows fork`, receipt `…1797753947`, digest `06e0177ca066651c` | **BROKEN**: the `.md` still lists all 9 rows. |
| Standing rows | `ZFLEET_LANE=p19 zfleet probe`, receipt `/tmp/fleet-tools/DL/zfleet-DL-fb2beba-1797753625.jsonl`, digest `7e3defd70341abe8` (re-derived by sha256) | **Survived**: `binary_sha256` `8455cbfa19bd1b63` matches on disk and in `row_bins`. pristine130, exh ×3, patch512, comp16, props300 and fork are all `[0]`; a4_compound is `[23, 3, 3, 1760]`, the D65 standing. "All nine rows clean 0" overstates it: a4's last count is 1760, not 0. |

## Notes
- #203 touched only `src/cli.rs`. Its single test uses the `s.7z`-named fixture, which is exactly the coincidence behind K1, so it cannot catch K1–K3.
- I changed nothing in the repo or the sibling checkouts. One slip: a refused `mkdir` left my first face run inside the p19 root. I moved those scratch files (`s.7z`, `OUT_*`) to `/tmp/rb27/w`, and `git status` is back to `?? ddfix/ ?? mp/`. My two probe receipts were added to `/tmp/fleet-tools/DL`.

**Verdict: BROKEN.** The serious classes are K2 and K4 (rc 0 deletion of user directories) and K3 (rc 0 wrong-content and lost-member extraction from the name-shift parser). K1 (wrong zero-name name) and B3 (sibling `?`, regex, `.md` rows) are also open. The standing battery and the literal `s.7z` recipe survived.
