<!-- Banked verbatim from /tmp/sonnet-out/round61-rebreak.md (the re-break run
     at 74e3f6c on merged b3bfa4b; the sonnet's own probe 9/9 digest
     70d4658f03c97e6c; 19,869-archive wide diff with 0 newly diverge). TWO
     classes bank for round-62: -->

**Verdict: BROKEN.** R61-B3 does not close; it carries forward as R62-B1. I also found one new class, R62-B2. Neither is a round-61 regression. The round-61 claims themselves (B1, B2, B4, B5) held on every face I tried.

I couldn't save the receipt: writing `/tmp/rb60/r61/round61-rebreak.md` was denied, so the full receipt is below and nothing is committed.

Setup: HEAD 74e3f6c, whose source matches b3bfa4b (74e3f6c only adds study and receipt files). Ours sha256 088b1cde…, 7zz 23.01 60fc00b4…, 25.01 e5ab3818…. No `-y`, stdin at EOF. The pre-r61 comparison build is 3b1134a (sha 5a416fb5…), in a worktree I added at `/tmp/rb62wt`. I left it in place so the "old" binary can be re-checked; remove it with `git worktree remove /tmp/rb62wt` when done.

## R62-B1: R61-B3 stays open
A file under a link that still points nowhere gets written through the link.

- **Archive:** `L -> a`, then `L/pwn`, then `a/x`, extracted with `x`.
- **Ours:** exit code 0, and it writes both `a/pwn` and `a/x`.
- **Both 7zz builds:** exit code 2 (`errno=2 … OUT/L/pwn`), and only `a/x` lands.
- **Cause:** ours creates `a` (the parent folder a *later* member needs) before it writes `L/pwn`. By then the link resolves, so the refusal added for B3 (`src/cli.rs:1607`) never fires.
- **Not a regression:** the pre-r61 build behaves the same. The `e` route matches 7zz.
- **Scope:** 42 faces. It reproduces with unix, sym1 and WSL links, link chains, two links, nested links, deeper targets, a later explicit `a` directory, and a directory child (`L/sub` lands as `a/sub`).
- **Pins:** r62_b1_base_unix ff79a5ec… (same file as the committed r61_b3_unix_implied), base_sym1 0257abe5…, base_wsl 0a68841e…, chain f5b737f6…, twolinks 88a3db8e…, linkdir b62647d5…, nested a94b45b9…, dirlater a704c71a…, mixed_deep 12885330….

## R62-B2: new class
A refused link inside a refused link never gets its parent folder made.

- **Archive:** `P -> .` (refused as dangerous), then `P/k -> ../../b` (also refused), then `z`.
- **z23:** exit code 2, creates the folder `P` and lands `z`.
- **z25:** exit code 2, writes its empty placeholder file `P` and lands `z`.
- **Ours:** exit code 1, lands only `z`. That matches neither build.
- **Scope:** every refused-parent type (unix `.`, `..`, `/etc`, `../x`; WSL; sym1; junction), at top level, under `m/`, and deeper (`P/q/k`: z23 creates both `P` and `P/q`).
- **Where ours does match:** if the child under the refused parent is a file, a folder or a safe link, ours creates `P` like z23 does.
- **Origin:** present before r61, but r61's keep-going change (B5) exposed it in the existing corpus, on `rnd60_0465`.
- **Pins:** udot_ldang 6b407701…, sym1esc ff3b97f6…, wslesc ba24059a…, jnesc d02c7dd2…, n1_uabs 5509d542…, deep 99ab4865…, abschild b2c0b959…, rnd60_0465 8ecd4e45….

All pins are listed in `/tmp/rb60/r61/rb62/pin/SHA256SUMS`.

## Faces

"Ours differs from both" counts the faces where ours matches neither 7zz build.

| Road | Faces | Ours differs from both |
|---|---|---|
| Committed r61 fixtures | 32 | 3: 2 are R62-B1; 1 is `b4_real_rn_ns` on `x`, where both 7zz builds stop at the overwrite prompt (banked prompt rule) |
| 1. Join law at depth 0–3, all link types | 6,240 `x` + 12,480 `x`/`e` | **0** (the first `e` pass gave only name-collision prompts, so I re-ran it with unique file names) |
| 2/3. B3 variants and the parent family | 208 | 47: 30 are R62-B1, 17 are banked prompt or same-run overwrite refusals |
| 5. Extra crafts | 32 + 178 | R62-B1 1; R62-B2 19; prompts 2 |
| 4. HEAD vs pre-r61 over 19,869 archives | 39,738 | 1,253 changed results. Of those, 1,084 newly match 7zz, 151 matched before and still match, 6 are prompts, **0 newly diverge**, and 12 still diverge (11 are R62-B1, 1 is R62-B2) |
| 4. `cargo test --workspace --release` | 415 passed / 0 failed / 2 ignored | — |
| zfleet probe | 9/9 rows at 0, a4 [23,3,3,1760] | — |

The probe receipt is `/tmp/fleet-tools/DL/zfleet-DL-74e3f6c-1798030442.jsonl`, digest **70d4658f03c97e6c**. Its `binary_sha256` (088b1cde0a9366ef) is the same as in the banked b3bfa4b receipt.

The test count is 415 (414 library tests plus 1 doc test). The r61 STATUS entry recorded 414 (413 + 1), measured on the fix lane before merge; this doesn't affect parity.

Not counted: overwrite prompts and same-run refusals (banked), name collisions on the `e` route (banked), and the `-ao*` switches. Ours has no `-ao*` switches and the ground rules exclude switches anyway.

## Disproof rows
| Claim | Attack | Result |
|---|---|---|
| R62-B1 is real | Manual `x` with all three binaries, then `find` | Survived: ours exit 0 with `O/a/pwn`; both 7zz exit 2 without it |
| R62-B2 is real | Manual `x` with all three binaries | Survived: ours `O/z` only; z23 folder `O/P` + `O/z`; z25 file `O/P` + `O/z` |
| The join grid is zero | Re-searched the raw `join.out` and `join_e.out` logs | Survived: 0 |
| No r61 regression | Counted results that matched 7zz before r61 but not now | Survived: 0 |
| Probe identity | `binary_sha256` vs the banked receipt | Survived: identical |
| HEAD has the claimed source | `git diff --stat b3bfa4b HEAD` | Survived: only study and receipt files changed |
