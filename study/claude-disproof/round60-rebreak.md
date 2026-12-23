<!-- Banked verbatim from /tmp/sonnet-out/round60-rebreak.md (the re-break
     run at 21cd263 on merged dce9726; the sonnet's own probe 9/9 digest
     186eea9ca8b991d8; the workspace battery 414/0/2; the z23 join law fitted
     at 2,552/2,552 rows). FIVE classes bank for round-61: -->
**Verdict: BROKEN.** The round-60 claim only partly holds. Of the five new classes below, two are regressions introduced by the r60 fix and three were already present before it.

I couldn't save the receipt: writes to both `/tmp/rb60/round60-rebreak.md` and `study/claude-disproof/round60-rebreak.md` were declined. The full receipt (face tables and disproof rows) is ready to write as soon as you allow one of those paths. Crafts, logs and pin shas are under `/tmp/rb60/r61/`, with full shas in `pin/SHA256SUMS`.

**Probe:** 9/9 rows `counts=[0]`, `a4_compound [23,3,3,1760]`. Receipt `/tmp/fleet-tools/DL/zfleet-DL-21cd263-1798018977.jsonl`, digest **186eea9ca8b991d8**. Its binary_sha256 is ead7915b771a049b, the same binary as the banked 57c53493f… receipt. The workspace tests pass: 414 passed, 0 failed, 2 ignored.

**What survives:**
- **The trailing separator (R60-B1):** all 11 r60 pins now match one or both builds, and the random-chain faces that moved all moved toward z23.
- **The unix backslash law (R60-B2):** 238 backslash faces, none diverging. The 44 that moved since r59 are all unix-typed and now match both builds.
- **The OnceLock umask:** 33 mode entries are identical at six umasks (022, 077, 002, 000, 027, 007) on both x and e. Eight concurrent extracts also give identical trees.

**What breaks.** First I fitted z23's join law: a `.` segment is simply deleted, and a `..` pops any trailing empty segments and then one name. That rule matches all 2,552 faces where z23 lands a link, with no misses.

- **R61-B1 (r60 regression), junction and sym0 only:** a `..` after an empty segment pops just the empty.
  - Example: `a\\..\a` lands `<OUT>/a/a` on ours and `<OUT>/a` on z23, while z25 refuses it. The r59 source matched z23.
  - The fix's own code comment calls this cell "unmeasured".
  - It accounts for 176 of the 288 x-route faces where ours matches neither build.
  - Pins: `r61_b1_top_jn_dblup` b286b1a3…, `r61_b1_top_sym0_dblup` 6b2737d1…, `r61_b1_top_jn_tailup` 96a32ea0…, `r61_b1_n1_jn_dblup` 0017a0dc…, `r61_b1_top_jn_drv_dblup` 870fa0ec….
- **R61-B2 (r60 regression):** a `.` after an empty segment eats the empty, so the close's "the dot folds with one separator" law is wrong.
  - Example: `a\\\.` lands `<OUT>/a/` on ours, `<OUT>/a//` on z23 and `<OUT>/a` on z25.
  - It accounts for the other 112 of the 288. No face needs both B1 and B2.
  - The drive-letter cell `C:\\.\a` already matched neither build at r59.
  - Pins: `r61_b2_top_jn_tripdot` 0a2ba8a1…, `r61_b2_top_sym0_dotdbl` 10561104…, `r61_b2_top_jn_drv_dot` 30d98683….
- **R61-B3 (pre-existing):** ours creates parent folders early, which turns a dangling link into a live one.
  - With members `L -> a`, `L/pwn`, `a/x`, ours writes `a/pwn` through the link at rc 0. Both builds fail with ENOENT, rc 2.
  - strace shows ours running `mkdirat OUT/a` before `symlinkat`. It happens for unix, sym1, WSL and junction links.
  - Pins: `r61_b3_unix_implied` ff79a5ec…, `r61_b3_jn_implied` 97d5cecb….
- **R61-B4 (pre-existing):** a file member followed by a child of it.
  - With `n`, `n/y`, `z`, ours makes `n` a folder and loses the file `n`. Both builds keep the file `n`, refuse `n/y`, and land `z`.
  - It reproduces on a real `7zz a -ms=off` + `7zz rn` archive: both builds end with a folder `n/y`, ours with a file `n` plus `z`. The solid version matches.
  - Round 29 noted a cousin of this as a "non-loss divergence" but never closed it.
  - Pins: `r61_b4_plain_top` c28f35ac…, `r61_b4_plain_nest` b500ad1a…, `r61_b4_real_rn_ns` 6c4e3c2d….
- **R61-B5 (pre-existing):** a file sitting where a later member needs a parent folder makes ours exit fatally. The trigger can be a raw-landed reparse-error link, an empty unix link, or a plain file.
  - Ours stops with `cannot create dir … File exists`, so the later `z` never lands. Both builds keep going and land `z`.
  - Pins: `r61_b5_rperr_top` 283f5468…, `r61_b5_unixempty_top` 0dc2907a…, `r61_b5_plain_dirchild` 69835704….

**Disproof rows (all survived):**
- **Classes are real:** a manual x run with `find -printf %l` across ours, z23, z25 and a patched build reproduced all 16 pins exactly.
- **B1/B2 are regressions:** I checked against a build of the r59 source (7ef2938). Its sha differs from the banked one only because the binary embeds its build paths.
- **The 288 count:** an independent readlink re-parse gives 270, plus 18 nested-depth faces the re-parse skipped, which is 288.
- **The classifier:** a patched build carrying z23's two join rules clears every join face. It moved no face that already agreed with one or both builds.
- **B3 mechanism:** confirmed by the strace order above.
- **B4 is not a crafting artifact:** the 7zz-authored `rn` archive reproduces it.

**Excluded from the counts (banked):**
- The r31 abort on writing under a dangling link: 666 random-chain faces.
- The intra-run replace prompt: 235 faces, plus the 10 standing corpus faces.
- e-route name collisions.

**Not touched:**
- The `.../7zippy` and `.../7zippy-p19` checkouts.
- Pins are not copied into `corpora/`.
- Nothing committed.
