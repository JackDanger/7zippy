<!-- Banked verbatim from /tmp/sonnet-out/round62-rebreak.md (the re-break run
     at f5d99ad on merged c62d7f4; the sonnet's own probe 9/9 digest
     47793db6ad840f02; 4390-face old-vs-new + 2500-chain sweep). THREE
     classes bank for round-63: -->

## Verdict: BROKEN — three classes (R63-B1, R63-B2, R63-B3), and R63-B2 is a regression caused by `c62d7f4`

HEAD is `f5d99ad`, which is `c62d7f4` plus one commit that only touches `study/`. Every run used `x -o<fresh>`, no `-y`, stdin `/dev/null`, against z23 (`/usr/local/bin/7zz` 23.01) and z25 (`/tmp/rb51/bin/v7zz` 25.01).

My comparator (`/tmp/rb63/s/rn.py`) treats ours rc 1 as equal to theirs rc 2 or 255. When a 7zz build stops at its replace prompt (rc 255), it also reruns that build with `-y`. A face counts as DIFF only if ours differs from all four of z23, z25, z23 -y and z25 -y.

### Standing receipts
| Row | Result |
|---|---|
| zfleet probe, all 9 rows | 9/9 `counts=[0]`, a4 `[23,3,3,1760]`. Receipt `zfleet-DL-f5d99ad-1798046281`, digest **`47793db6ad840f02`**. `binary_sha256 154a3167d76535f2` is the same binary as the banked `0f8cfe23bd7b8165` receipt. |
| 17 r62 pins at HEAD | 17/17 match a 7zz build (9 match both, 8 match z23 only) |
| Battery | 416 passed / 0 failed / 2 ignored |
| Corpus, 341 archives on all three engines | 339 match. The 2 DIFFs are the closed K-class fixtures `r28_k3_m2` and `r29_k1_xdotdot`, which `src/cli.rs` already asserts. |
| Random sweep 1 (1500 archives, seed 6301, path collisions allowed) | 35 DIFF; every one shrinks to B1, B2 or B3 |
| Random sweep 2 (2500 archives, seed 6302): links as ancestors, chains, depth 1..5, no file at an ancestor path, no backslash targets | **0 DIFF** |
| Old-vs-new diff, b3bfa4b vs HEAD (4390 archives) | 561 changed. 462 went from DIFF to matching (the r62 fix). **5 went from matching to DIFF; those are R63-B2.** The 19 corpus fixtures that changed are the r61_b3 and r62 ones, as intended. |

### R63-B1: a directory member is created after a later file at its parent path (existed before r62)
- **Face:** archive order `[b/x (dir), b (file)]`.
- **Both builds:** create `D:b D:b/x` first, then refuse file `b`, with or without `-y`.
- **Ours:** writes the file `b` first, then refuses the dir with "Not a directory". Tree `F:b`.
- **Trace:** strace shows ours calls `openat(b, O_CREAT)` before `mkdirat(b/x)`.
- **Real archive:** it reproduces with an archive 7zz made itself (`7zz a` + `7zz rn`, LZMA2): `r63_b1_real_rn_dirchild` `8d8e890d7346b7d3…`.
- **Other pins:** `childdir` `dd377d20…`, `childdir2` `8a341eef…`, `deepdir` `765ef9ef…`, `childdir_sib` `a62b934b…`.
- **Law broken:** r61-B4 ("the child landed first keeps the dir") when the child is a directory member.

### R63-B2: the ancestor dir r62 paints gets two different treatments in one run (regression at c62d7f4)
- **Later file on the painted dir:** ours deletes the dir and writes the file. That is z23's `-y` result, and ours' message still says "skipped".
- **Later link on the painted dir:** ours stops with "Cannot replace … ours refuses non-interactively". That is the no-`-y` stop.
- **Example:** `r63_b2_reap_then_linkabort` `50f6353a…`, members `[a/P→../P, a (file), b/c→../x, b→x]`:
  - ours (HEAD): `f:a d:b`
  - ours (b3bfa4b): `f:a l:b→x`, which is exactly z23 -y
  - z23: `d:a`; z23 -y: `f:a l:b→x`
  - z25: `d:a f:a/P`; z25 -y: adds `d:b f:b/c`
- **Other pins:** `reap_then_linkabort_sib` `24ea31d6…`, `reap_deep` `bce523de…`, `rnd_00358` `bcadeb7d…`, `rnd_00945` `6015335e…`.
- **Wording-only note (not a tree class):** on a real `7zz a -snl` + `rn` archive (`8d4cc4f5…`) the tree matches z23 -y, but ours reports "the member is skipped" for a file it did land.

### R63-B3: ours mixes z23 and z25 rules for backslashes in WSL link targets (existed before r62)
- **Lead backslash** (`\tgt`): ours refuses, like z23.
- **Backslash elsewhere** (`..\x`, `a\b`, `C:\x`): ours lands the raw text, like z25. z23 converts `\` to `/`, so it refuses `..\x` and lands `a/b` and `C:/x`.
- **Result:** an archive with two of these faces lands a tree neither build makes. 31 of the 35 DIFFs in sweep 1 are this class.
- **Pins:** `wsl_lead_dotdot` `52c0f3c9…`, `wsl_lead_rel` `b27471de…`, `wsl_dang_rel` `3dc5dc3b…`.

### Roads with no class found
- **Road 1** (painted-ancestor depth, links-first ordering, shared ancestors): 0 DIFF apart from B2.
- **Road 2** (file under a dangling WSL/sym1/junction/unix link chain): 0 DIFF in 2500.
- **Road 4** (the r61-B3 ENOENT refusal law): holds on every pin. The only places a refusal is skipped are the collision faces in B1 and B2.

### My own disproof rows
| Claim | Attack | Result |
|---|---|---|
| B1 is real | raw `find` and strace on ours, z23 and the b3bfa4b build | survived |
| B2 is a regression | raw `find` on the pin with HEAD, b3bfa4b, z23 with and without `-y`, z25 with and without `-y` | survived |
| B3 trees | `readlink` output from all three engines plus b3bfa4b | survived |
| The probe ran the banked binary | `binary_sha256` in both receipts | survived |
| No later commit changes what these claims depend on | `git diff c62d7f4 HEAD` | survived: only `study/` |

I did not run "the quads"; I couldn't find the harness that name refers to. The 14 pins, `SHA256SUMS` and my scripts are in `/tmp/rb63/pin/`, and the run logs are in `/tmp/rb63/*.out`. Writing this receipt to `/tmp/rb63/round62-rebreak.md` was not permitted, so the verdict exists only in this message. Nothing was committed or pushed.
