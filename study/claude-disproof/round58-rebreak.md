<!-- Banked verbatim from /tmp/sonnet-out/round58-rebreak.md (the re-break run
     at ce06580 on merged 29f6707; the sonnet's own probe 9/9 digest
     cba3193e04b5d5e4; 8964-face wide diff; the pre-fix build disproves the
     regression). TWO classes bank for round-59 (B1 = the r58 REGRESSION): -->

# Round-58 re-break: BROKEN (R59-B1, R59-B2)

The round-58 fix for link targets works. Its new `..` check does not: it lets through symlinks that point outside the output directory (OUT). Both 7zz builds refuse those links, and so did the pre-58 build f787222. At 29f6707 they land with rc 0.

**Cause:** `link_target_escapes_out` in `src/cli.rs` only compares the number of `..` parts with the number of real names in the target. It ignores their order and the member's own folder depth.

**What 23.01 does (my formula, fitted to 510 of 510 measured faces with no misses):** walk the target one part at a time, counting a name as +1 and `..` as −1.
- **Unix, flags=1 and WSL links:** the link lands only if the count, starting from the member's folder depth, never goes below 0, and the target's own count ends above 0.
- **Flags=0 and junction links:** the same rule, but starting from 0.

25.01 refuses every `..` target and leaves a 0-byte file.

## R59-B1: relative links that escape OUT now land (unix, sym1, WSL; x and e)

| Member → target | 23.01 | 25.01 | Ours |
|---|---|---|---|
| top-level `s -> ../sub/tgt` | refuses, rc 2 | 0-byte file, rc 2 | **lands, rc 0** |
| top-level `s -> ../x/y/z` | refuses | 0-byte file | **lands** |
| top-level `s -> a/../../b/c` (also `a//../..`, `a/./../..`, `x/../../sub/tgt`) | refuses | 0-byte file | **lands** |
| `sub/s -> ../../a/b/c` | refuses | 0-byte file | **lands** |
| `s -> ../../…/tmp/R59ESC/…` | refuses | 0-byte file | **lands, pointing into /tmp** |

- **A file member behind the link (`[s -> ../VIC/a/b, s/pwn]`):** ours does not write through the link. But the result matches neither build: 23.01 refuses the link and lands `s/pwn`, while ours lands the link and refuses `s/pwn`.

## R59-B2: flags=0 and junction links resolve outside OUT

- **Faces:** `a/../../b/c`, `a//../../b/c`, `a/./../../b/c` and `x/../../sub/tgt`, at every depth.
- **Ours:** resolving the `..` parts climbs above OUT, so it lands `s -> <OUT>/../b/c`, an absolute path outside OUT.
- **Both builds:** refuse.
- **Why the r58 check misses it:** the extra check for these types only catches targets that start with `..`.

## Pinned fixtures (sha256 prefix)

All are in `/tmp/rb54/rb55/r56/r57/r58/r59/pin/`; nothing is committed.

| Fixture | sha256 |
|---|---|
| r59_top_unix_upsub | 95d015638d816940 |
| r59_top_sym1_upsub | c82e854b1c3a8390 |
| r59_top_wsl_updown3 | 2e58d08f715b36a1 |
| r59_top_unix_dipback | b3cf3e48f94c54e9 |
| r59_n1_sym1_upupab | 98c0962e2c537d6f |
| r59_escape_deep_tmp | fc2e5e6a87430abe |
| r59_neighbor_through | 45010c716c1b1196 |
| r59_top_jn_dipback | e7f9003ead31f8bd |
| r59_top_sym0_slup | 9483e58123029066 |
| r59_n1_jn_dipback | 8326e891193169d8 |
| r59_n3_sym0_dotsl_mid | 374ef11bdf7850ac |

## What held

- **Probe:** `zfleet-DL-ce06580-1798006143`, digest **cba3193e04b5d5e4**. All 9 rows are `counts=[0]` and a4_compound is `[23,3,3,1760]`. The binary_sha256 is bac2fd1638cb00b2, the same as the banked receipt.
- **Road 1, stored target bytes:** 38 crafts, each run with x and e, gave 0 faces where ours differs from both builds. They covered:
  - one target mixing band, raw invalid, emoji and U+FFFD characters across several segments;
  - a U+FFFD-only target;
  - `/` and `..` spelled with band characters;
  - band, raw and emoji characters next to `..`;
  - overlong and CESU encodings.
- **Road 3, band-named folders:** a safe link inside, a dangerous neighbour, a WSL link and a junction all match one of the builds.
- **Road 2, `..` targets that never dip below OUT:** they match 23.01 at every depth and for every link type.
- **Battery:** 412 passed, 0 failed, 2 ignored.
- **Road 4, wide diff of 29f6707 against f787222:** 8964 faces, 85 diffs across 28 archives.
  - 25 archives now match 23.01, which is the intended round-58 change.
  - The other 3 are this same R59-B1 face (`a58_d_top_{sym1,unix,wsl}_upsub`), which was already in round 58's own crafts.

## Disproof rows (all survived)

| Claim | Attack | Result |
|---|---|---|
| Binary identity | fresh-build sha256 vs the receipt | both bac2fd1638cb00b2 |
| The breaks are real | reran by hand outside the runner on all four binaries, x and e | reproduced (my first hand run had a path mistake; the rerun is the evidence) |
| The 23.01 formula | predicted every printed face and compared | 510 of 510 |
| It's a regression | a clean f787222 build (8532724f70e26967) | refuses every break face |
| Probe counts | re-read from the JSONL | match the table above |

## Not run

The `-f`, no-streams, fd-pool and pairs route checks of the `..` counting, and the quads. The break doesn't depend on them, but the fix round should rerun them.

## Likely fix

Use the formula above with the member's folder depth as the starting count. For flags=0 and junction links, start from 0 and drop the separate starts-with-`..` check. The existing r58_b2 fixtures still land under that rule.

The receipt is at `/tmp/rb54/rb55/r56/r57/r58/r59/round58-rebreak.md` (sha256 33e8e3d1bed754f7). The repo is clean; I only built in `target/`.
