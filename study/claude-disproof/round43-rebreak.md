# Round-43 re-break: **SURVIVED**

I could not break either round-43 class. Every face that moved against r42 (`7739919`) now matches both 7zz builds, no face moved anywhere outside the dot/empty-component dir-name archives, and the standing rows are clean.

The hunt did find three pre-existing classes and confirmed one already on record. All of them are identical on r41, r42 and HEAD, so none counts as a round-43 break. The first is a data-loss bug: it is the file-side twin of R42-B1 and the next work to queue.

**Setup**
- **HEAD:** `55b85fa`. src/ is identical to the receipt build `07a60cf`; `git diff 07a60cf HEAD --stat -- src` is empty.
- **Binary:** the on-disk p19 binary sha256 is `41c611f2eef12268…`. That equals `binary_sha256` in the close receipt `zfleet-DL-07a60cf-1797900014.jsonl`, whose sha256 prefix `9c14e76267e950c2` equals its printed digest.
- **Comparator:** "r42" is `7739919`, built fresh at `/tmp/rb43/x/r42` (sha `5223e814…`). It differs from round 42's `388ab7f5`, probably because the sibling checkouts are different builds. r41 is at `/tmp/rb40/x/r41b`.
- **Crafts:** 50 new ones in `/tmp/rb43/c` and `/tmp/rb43/c2`, made with `ren.py` from N_xdot. Every craft passes `7zz t`.
- **Grid:** `/tmp/rb43/bin/grid.sh` runs z23 and z25 with `-y`, ours, and r42, over 9 seeds, on both `x` and `e`. `/tmp/rb43/bin/ny.sh` runs 7zz without `-y` (stdin `/dev/null`).

## The round-43 claims, attacked

| claim | attack (command) | result |
|---|---|---|
| e takes the last component; an empty/dot tail acts on nothing, at any depth | `grid.sh c/*.7z` (g1.out): R_pq `p/q/.`, R_pqr `p/q/r/.`, R_pqs `p/q/`, R_pqrs `p/q/r/`, R_pqdd `p/q/./.`, R_dqd `./q2/.`, plus the anti twins A_pq/A_pqr/A_pqs/A_pqdd/A_qdot, 9 seeds each | **survived**: every face OK against z23 = z25, e.g. A_pq e with `mkdir -p p/q` keeps `p/q` on all builds. The 63 r42→HEAD moves among them all land on OK. |
| a plain anti on e still deletes | A_q (anti `q`), A_dq (`./q`), A_pdq (`p/./q`), X3 (`p/q/.` + anti `q`), X4 (`q/.` + anti `q`), E_x/E_dx | **survived**: all OK |
| the x route keeps the r42 strip | the same crafts on x, plus S_a2dot, N_xdot, A_xSS., X1/X2/X9 | **survived**: all OK apart from the standing rc-1-vs-rc-2 split (same tree, user file at `x`) |
| the no-real-component latch lands no node, anti form included | Z_dsd/Z_dss/Z_ddd/ZA_dsd/ZA_dss/KZ, plus AA_dot (anti dir `./.` + anti file `.`) | **survived**: OK. The pre-existing Z_d/Z_dot/Z_e stray `_` is also fixed now (they moved to OK). |
| the -f probe rides the gate | `f.sh` (f1.out): K_ord, N_xdot, R_pq, A_pq, `e -f {0,7,9,11}`, 3 seeds | **survived**: `e -f 7` with `mkdir x` keeps `x` like 7zz (r42 deleted it), and `e -f 0` has no stray `q`/`x` (r42 had one). The only other deltas are on the `-f 0` rows, where 7zz's name wildcard `x` also selects `x/_` recursively; that is a selection-semantics mismatch, not a split. An IDX pointing at a different member (9, 11) matches. |
| the r42 re-break matrix holds | `grid.sh` on `/tmp/rb41/c`, `/tmp/rb42/c` and the r41–r43 fixtures: 1422 faces (g2.out) | **survived**: 919 OK, 265 OK+moved, **0 moved-into-divergence**. The 238 unmoved divergences are all on record: leading slash (P_*, Z_sl/ss/sdot, ZA_sl/ss), the `a//b` K4 rc split (M_*), A_abdot, and the rc-1-vs-rc-2 split. |
| D5 / K2 interpolation | AF_dot (anti FILE `.`) with `_=OLD`, x and e | **survived** under the `-y` convention: `_` is deleted like 7zz `-y`. The anti-FILE `.` on e deletes `_` per route, as claimed. |

**Regressions on 31..42**
- **Whole-tree differential**, ours vs r42 (`bin/oo.sh`, umask 022): **faces=3462, diff=117.**
  - The moves split as 18 on committed fixtures, 21 on rb41 crafts, 51 on rb42 crafts and 27 on rb43 crafts.
  - **Zero** moved faces in the rb28..rb40 corpora.
  - All 117 re-run against both oracles under the same seeds (g3.out): **117 OK+moved, 0 divergent.**
- **dmx:** 375/375 OK, and `diff` against `/tmp/rb42/dmx.out` is empty.
- **M1 (`m1run.sh`) and cap:** diff 0 against r42's outputs for both.
- **K-grid:** 269 rows, `diff kg.ours kg.r42` empty (249 OK plus the 20 standing DIFF rows).

**Standing rows, my own probe**
- Receipt: `/tmp/fleet-tools/DL/zfleet-DL-db75950-1797902736.jsonl`.
- Digest: **`76f87784bec26b19`**, recomputed with sha256sum.
- `binary_sha256` is `41c611f2eef12268`, equal to the on-disk p19 binary.
- pristine130, exh×3, patch512, comp16, props300 and fork are all 0; a4 is `[23,3,3,1760]`.
- It is a correctness probe with no timed window, so the bench lock was not taken. The stamp left in the lock is still the stale `HOLDER=rb41-rebreak PID=577617`.
- The probe built from `7zippy-disproof` at `db75950`, whose src equals `55b85fa`.

## New lanes: pre-existing classes (identical on r41, r42 and HEAD, so not round-43 breaks)

**P1. On e, a FILE whose last component is empty or `.` silently overwrites the user's `_`.**
- Affected names: `x/.`, `x/`, `p/q/.`, `./.`.
- Command: `ny.sh c/F_xdotx.7z e 'echo OLD>_'`. F_xdotx has no colliding anti items.
  - z23 and z25: rc255 at "Would you like to replace the existing file", `_`=OLD kept.
  - ours, r42 and r41: rc0, `_`=`A`.
- The same holds for F_xdot2, F_xsl2, F_pqdot, F_dsd and F_dsdx on e.
- **Cause:** the K2 guard tests `is_dot_only_member(stored)` on the full name, not on the flattened tail. This is the file-side twin of R42-B1. Ours' own law ("a live file at the alias is never overwritten silently") holds for the plain `.` member on e and on the no-anti `r29_l_dotmem` (rc1 refuse).

**P2. On x, the K2 guard is bypassed in archives that carry anti items.**
- Command: `ny.sh c/F_dot.7z x 'echo OLD>_'`, a FILE named `.`.
  - 7zz: rc255, OLD kept.
  - ours: rc0, OLD overwritten with `A`.
- The same holds for F_dsl `./` and KE2/KE4. The same FILE `.` refuses on e.
- The control F_dotx, where I renamed the anti items away, refuses on x too. So the bypass depends on the anti items in the archive.

**P3. A FILE named `./.` on x refuses the whole run.**
- Command: `ny.sh c/F_dsdx.7z x true` gives ours rc1 "cannot replace OUT: a member owns this returned path", with nothing landed.
- z23 and z25 land it at `_` at rc0, and e matches.
- This is the file-side twin of R42-B2.

**P4 (already on record). Dir names containing `..` (`x/..`, `..`) hit the unsafe-path refusal.**
- Ours stops at rc1; z23 and z25 strip the component and finish at rc0 (g1.out: R_xdd, R_dd, A_xdd).
- This is the conservative refusal family the round-42 report filed for leading slashes, and r42 is unmoved on it.

**Convention note, not a break.** Without `-y`, 7zz prompts before **every** anti-file delete: `ny.sh N_xdot.7z x 'echo OLD>y'` gives rc255 with `y` kept. The anti-file matrix and D5 are therefore measured against the `-y` face, while K2 uses the no-`-y` face. P1 and P2 break the second of those conventions.

## Disproof rows

| claim | attack | result |
|---|---|---|
| no moved face diverges | every moved face across g1–g4 plus the 117 oo moves re-checked against z23 and z25 | survived: no face is both DIV and MOVED |
| P1/P2 are not a `-y` artifact | compared with and without `-y` | survived: with `-y` 7zz overwrites (grid OK), without `-y` it prompts and keeps OLD. Ours refuses the plain `.` without anti items, so its own law applies. |
| P1–P3 are not round-43 regressions | r41 and r42 on the same faces | survived: identical on all three builds |
| the receipt is for this binary | `sha256sum` of the binary and of the receipt | survived: `41c611f2…` and digest `76f87784…` |
| the 117 count holds | `grep -c ^DIFF oo022.out` gives 117, which is 39 archive×route groups × 3 seeds | survived |

**Verdict: SURVIVED.** Both M1-P-18 classes close, with no regression on the 31..42 faces or the standing rows. The pre-existing K2 file-tail gaps (P1–P3) are the next lane, and P1 comes first: it overwrites a user file at rc 0.

I changed nothing in the repo. `git status` shows only the pre-existing `ddfix/` and `mp/`, and HEAD and the binary are unchanged. All scratch work is in `/tmp/rb43` (`c/`, `c2/`, `bin/`, `g1`–`g4.out`, `oo022.out`, `f1.out`, `dmx.out`, `m1.out`, `cap.out`, `kg.*`).
