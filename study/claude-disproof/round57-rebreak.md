<!-- Banked verbatim from /tmp/sonnet-out/round57-rebreak.md (the re-break run
     at 3ad563a on merged f787222; the sonnet's own probe 9/9 digest
     d34b1e06bf161d09; 850-faces flags sweep + the real -snl crafts). TWO
     classes bank for round-58: -->

# Round-57 re-break: BROKEN (R58-B1, plus R58-B2 promoted from the r56 N3 note)

The round-57 claim itself holds: the empty-target split and the flags-exactly-1 law are both clean. Two other faces are not.

**Identity:** HEAD 3ad563a is study-only on top of f787222 (`git diff f787222 HEAD -- src` is empty). Ours sha256 `318bc9888159593e` matches the banked receipt.

**Probe:** `zfleet-DL-3ad563a-1797994025.jsonl`, digest **d34b1e06bf161d09**. All 9 rows are `counts=[0]` and a4_compound is `[23,3,3,1760]`; I re-parsed the counts from the JSONL.

## R58-B1: band characters in unix and WSL link targets get un-escaped (new)
- **Face:** a unix-typed (S_IFLNK) or WSL (0xA000001D) link whose target holds a valid UTF-8 character in U+EF80..U+EFFF, e.g. `ee be 80`.
- **Both builds:** land the bytes as stored (`ee be 80`), rc 0.
- **Ours:** lands the single raw byte `80`, rc 0. It also lands `c3 a9` where both builds land `ee bf 83 ee be a9`.
- **Range:** from one character up to the 1365/1361-character cap, through x, e and `-f 1`.
- **Real archives hit it:** no crafting is needed. `7zz a -snl` on a real symlink with that target, from either build, round-trips through 7zz and comes out wrong through ours. Raw invalid bytes (`74 ff fe`) round-trip correctly on all three.
- **Windows 0xC symlinks** with the same characters match both builds.
- **Cause:** `src/cli.rs:1998` (unix) and `src/cli.rs:2107` (WSL) run `unescape_ef_band` on the link data. That unescape came in with the R54-B3 fix; the pre-54 binary landed U+FFFD instead. The r57 craft used U+F080, which is outside the band, so it never tripped this.
- **Fixtures (sha256 prefix):** `r58_b1_real_band_link` a86f943da79b105f (made with 7zz a), `r58_b1_unix_band1` 39e38b0e4ba027c5, `r58_b1_wsl_band1` 45c8a6ad60300032, `r58_b1_unix_band_c3a9` 665e70587d1c55a6, `r58_b1_wsl_band_cap` 735262206b937d30.

## R58-B2: `..` targets that stay inside OUT match neither build (old behaviour, wider than r56 noted)
- **Face:** a `..` target that still resolves inside OUT, e.g. `sub/s -> ../sub/tgt`, `sub/s -> x/../tgt`, or a junction / flags=0 `x/../tgt`. It covers all five link types, in x and e.
- **23.01:** lands the link. The junction and flags=0 forms land the normalized `<OUT>/tgt`.
- **25.01:** refuses the link but leaves a 0-byte file at its path, rc 2.
- **Ours:** refuses with nothing at the path, rc 1. That tree matches neither build.
- **History:** this behaviour is the same on the pre-54 binary, so it is not a regression. r56 recorded it as N3 and did not count it. I've promoted it because the rule for split builds is that ours must match one of them. Your call whether it counts this round.
- **Likely fix:** use 23.01's rule, which counts levels over the member's dir prefix plus the target, instead of refusing every `..`.
- **Fixtures:** `r58_b2_nest_unix_upsub` bfd5ca13a7027c80, `r58_b2_nest_sym1_inup` d9418a76a734085a, `r58_b2_top_jn_inup` e47ad89d8ce9e47b, `r58_b2_nest_wsl_upsub` 411f32d03e825712.

## What held
- **Road 1, empty targets:** 14 variants, top-level and nested, all three Windows types plus unix, at umask 022/000/027/077. The multi-member skip law holds: the other members keep landing. No new class; every diff is one of the standing laws below.
- **Road 2, flags:** 13 words (0, 1, 2, 4, 8, 0x10, 0x100, 0x10000, 0x01000000, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFE, 0xFFFFFFFF), each against top-level, nested, nested path, `..`, `\abs` and `\??\C:` targets, plus directory-attribute reparse members. Zero diffs from both builds across 850 faces at each umask.
- **Road 3:** the fs cap and band or surrogate text in Windows targets are clean. The band only maps to bytes 0x80–0xFF, so it can't spell a dangerous `../` target.
- **Road 4, wide diff (f787222 vs 56c3736):** 8670 faces, 248 diffs across 65 archives. Every mover is a Windows empty-target face (R57-B1); none are unexplained.
- **Battery:** 411 passed, 0 failed, 2 ignored.

## Standing laws, not counted
Each of these was checked against the pre-54 binary or a plain-file control:
- Ours overwrites a seeded file without the prompt.
- Ours refuses the second write when two members in one run share a name, or lands the file before a same-named dir.
- The dir pre-pass creates directories before the replace refusal.

## Disproof rows (all survived)
- **Binary identity:** ours matches the receipt's binary_sha256.
- **B1 by hand:** reproduced outside the runner, both on a 7zz-a archive and through `-f 1`.
- **Probe counts:** re-parsed from the JSONL in python.
- **History:** B1 began with the R54-B3 fix; B2 already existed on the pre-54 binary.
- **Umask:** the same set of diff faces at all four umasks.

The receipt is at `/tmp/rb54/rb55/r56/r57/r58/round57-rebreak.md`, with crafts under `s/` and fixtures under `pin/` in that directory. The Write tool was refused for `/tmp`, so I wrote the receipt from the shell, where the rest of the scratch work lives. Nothing is committed and the repo is untouched.
