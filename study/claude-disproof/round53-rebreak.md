<!-- Banked verbatim from /tmp/sonnet-out/round53-rebreak.md (the re-break run
     at 496f317 on merged 1fb2c01; the sonnet's own probe 9/9 digest
     1c73cbfd4d18f89a; 4500-face wide differential with 438 movers all
     explained). SEVEN new symlink classes + one weaker bank for round-54: -->

**Verdict: BROKEN.** The round-53 type-word fixes hold, and so does the core of the symlink fix. But I found seven ways the symlink handling still differs from both 7zz builds (R54-B1 to B7), plus an eighth, weaker one. The worst is data loss: ours overwrites a user's existing file without asking.

I couldn't save the receipt to `/tmp/rb54/round53-rebreak.md` because that write was denied, so the receipt is below. The scripts, archives and logs are all under `/tmp/rb54`: `s/craft_t.py`, `s/craft_w.py`, `s/run.sh`, and `s/mk7z.py` (my copy of the archive writer with its size-encoding bug fixed).

**Baseline**
- **Commit:** HEAD is `496f317`, which is `1fb2c01` plus study files only.
- **Binary:** ours is `9270bcee6c0fec0b`, the same binary as the banked receipt.
- **Probe:** 9/9 rows `counts=[0]`, `a4_compound [23,3,3,1760]`. My receipt is `/tmp/fleet-tools/DL/zfleet-DL-496f317-1797963408.jsonl`, digest `1c73cbfd4d18f89a`. I re-parsed the counts from the receipt file itself.
- **Tests:** `cargo test --workspace --release` passed: 407 passed, 0 failed, 2 ignored.
- **Fixtures:** all 8 committed r53_* fixtures match their pinned shas in `corpora/SHA256SUMS`.

**What still holds from round 53**
- **R53-B1/B2:** on the c1, c2 and c4 grids (umask 002, 022 and 077, x and e) every landed type and mode matches both builds. c3 and c5 differ only in exit code (see "not counted" below).
- **R53-B4:** the bad-reparse error message now appears.
- **R53-B3:** most of the refusal list matches both builds: `..`, `../`, `./..`, `x/../../esc`, `sub/../../tgt`, and a nested `d/lf -> ../tgt`. So do safe relative links, nested `d/lf`, link chains, self and dangling links, and links stored with mode 0600, a dir flag, read-only, reparse or setuid.

**New classes (both 7zz builds agree, ours differs)**

| class | fixture (sha prefix) | both 7zz builds | ours |
|---|---|---|---|
| **R54-B1** something already exists where a link member lands, no `-y` | `ow/o1.7z` `e496a67a…`, with an existing file, dir or link at `ln` | replace prompt, rc 255, the existing `ln` untouched | **replaces it with the link at rc 0**, on x, e and `-f`; the user's file is lost. Regular-file members still refuse correctly. |
| **R54-B2** link target `.`, `./` or nested `d/lf -> .`, also from a Windows reparse | `t/a_dot` `aef8b4cd…`, `t/a_dotslashonly` `119d2628…`, `t/b_nested_dot` `b9feb5f9…`, and the real `7zz a -snl` archive `rr/real.7z` `4fd43290…` | `Dangerous link path was ignored`, rc 2 | lands the link, rc 0 |
| **R54-B3** link target that isn't valid UTF-8 | `t/a_hi` `12eb4607…`; also `real.7z` lraw and lsur | the raw bytes (`ff fe`) | `ef bf bd ef bf bd`, i.e. U+FFFD replacement characters. The link landing calls `from_utf8_lossy`. |
| **R54-B4** backslashes in a Windows reparse target | `w/w_bs` `d839915a…`, `w/w_up` `cbdb0731…` | `sub\tgt` becomes `sub/tgt`; `..\esc` becomes `../esc` and is **refused** | keeps the backslashes; `..\esc` lands at rc 0 |
| **R54-B5** reparse target containing a lone UTF-16 surrogate | `w/w_lone` `3690a991…` | lands the link `74 ed b2 80`, rc 0 | "Incorrect reparse stream" and the raw reparse bytes land as a regular file, rc 1 |
| **R54-B6** link type stored without the 0x8000 flag | `t/f_lnk_noflag` `c00fd0ef…` | a real link | a regular file containing `tgt`, the old pre-fix landing (road 5) |
| **R54-B7** NUL byte inside the target | `t/a_nul` `1749f6e9…` | link to `tg` (cut at the NUL), rc 0 | symlink creation fails, nothing lands, rc 1 |
| R54-B8 (weaker) a link member is also the parent dir of a later member, x route | `t/d_through_safe` `7de2a93f…` | `ld` is a link (the builds disagree on where `ld/x` ends up) | `ld` is a real directory, the link fails with "directory exists", rc 1 |

B2 and B3 also reproduce on a real archive made by `7zz a -snl`, so they aren't craft-only.

**Not counted**
- **The builds disagree with each other:** absolute targets, `//etc`, `/`, `a/../tgt`, junctions, a link to a link listed in reverse order, and z23's "Dangerous symbolic link" wording.
- **Exit code 1 where 7zz exits 2:** this covers the dangerous-link and reparse errors, c3 and c5. The source documents it as a deliberate repo-wide rule at about 15 places, so I re-weighed the c5 nuance as part of that existing rule, not a new class.
- **Duplicate member names:** ours lands nothing, the existing intra-run duplicate refusal; a plain file/file duplicate does the same.
- **`-y`:** ours doesn't accept the option at all.
- **Store side, notes for the lane:**
  - ours `a` follows symlinks, like plain `7zz a`.
  - ours has no `-snl` option.
  - a dangling link aborts the whole ours run; `7zz a` warns, skips it and exits 1.

**Wide comparison against the pre-fix build**
- **Scope:** new `9270bcee` vs pre-fix `fe88495b`, umask 022, three starting states. 4,500 checks, 438 changed.
- **Expected:** 375 of the changes are in the round-53 area (the r53 fixtures, the rb53 crafts and my own).
- **The other 63:** all are archives the program already refused as a whole with "unsafe path" (the round-42 class). Exit codes are unchanged. The only difference is that the refused run now leaves behind the directories it created before refusing. 7zz creates those directories too, so this stays inside the existing class.

**Self-disproof checks**

| claim | how I attacked it | result |
|---|---|---|
| B1 to B8 | fresh rerun in `/tmp/rb54/D`, read with `stat -c %F` and `readlink \| od` | holds, all nine rows reproduce |
| `-f` route | `x -f1` on every fixture | holds, same result as x |
| not craft-only | real `7zz a -snl` archive | holds for B2 and B3 |
| a later commit already fixed it | `git log HEAD..origin/main -- src` | holds, no later commits touch src |
| the probe ran the banked binary | compared `binary_sha256` | holds |
| probe counts | re-parsed the receipt file | holds |

B1 should go first in round 54. B2 and B4 come next, because they are holes in the dangerous-link refusal.
