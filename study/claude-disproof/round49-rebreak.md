<!-- Banked verbatim from /tmp/sonnet-out/round49-rebreak.md (the re-break
     run at bf41b1d on top of merged 546f764; the sonnet's own probe 9/9,
     receipt digest 3ec7c56417dc2b27). Its R50-B1 = the round-47
     regression at header.rs push_wtf8_codepoint (a valid surrogate PAIR
     decodes to U+10000+ but the pusher writes the 3-byte form; mangled
     astral names alias valid names and overwrite unrelated live files at
     rc 0) — round-50's round. The round-49 claims hold on 22 name-set
     sweeps; faces closed at roads 1-6. -->
# Round-49 re-break verdict: BROKEN (new class R50-B1)

The three round-49 classes all hold. But a decode bug from round 47 is still in the tree: every valid name with a character outside the Basic Multilingual Plane (emoji, CJK Ext-B and other U+10000+ chars) extracts under the wrong bytes at rc 0. In the realistic case it overwrites an unrelated live file with no prompt.

**Build identity.** HEAD is bf41b1d. The only change since 546f764 is four study/receipt files, so `src/` is the fix tree. I rebuilt the release binary (`b85b90d26aa50524…`).

**My probe.** All nine standing rows are clean: eight at `counts=[0]` and a4_compound at `[23, 3, 3, 1760]`. Receipt `/tmp/fleet-tools/DL/zfleet-DL-bf41b1d-1797939795.jsonl`, digest **3ec7c56417dc2b27**. Its `binary_sha256` (b85b90d26aa50524) is the same as in the banked 546f764 receipt. The bench-lock stamp names `rb47-rebreak PID=880055`, which is no longer alive (a dead holder).

## R50-B1: non-BMP names are decoded wrong (silent wrong name and live-file overwrite at rc 0)

**Cause.** At `src/container/header.rs:49-50`, a valid surrogate pair is decoded to a character at U+10000 or above. That character is then passed to `push_wtf8_codepoint`, which only writes the 3-byte form (correct only up to U+FFFF). The first byte becomes `0xE0 | (cp>>12)`, which mangles the top bits.

**Regression point.** Round 47 introduced it (3a5edfd). The pre-r47 build lands `F0 9F 98 80` correctly; the pre-r48, pre-r49 and current builds all write `FF 98 80`. The archive-writing side is correct: ours stores `D83D DE00`, the same as both 7zz builds.

Measured faces (7zz 23.01 and 25.01 agreed on every row):

| Face (archive sha prefix) | Ours | 7zz 23 / 25 |
|---|---|---|
| `q😀`, emoji (c2b4ef057547ed07) | rc 0, lands `71 FF 98 80` | rc 0, lands `71 F0 9F 98 80` |
| CJK Ext-B U+20000 + U+2A6D6 (b3af3e1bdfb622d3) | rc 0, lands `E0 80 80 EA 9B 96` | rc 0, original bytes |
| U+10FFFF (inside bec3b13b) | rc 0, lands `EF BF BF`, i.e. **U+FFFF, a different valid name** | `F4 8F BF BF` |
| U+10000 and U+30000 in one archive (5fba538c4f94d666) | both become `F0 80 80`: **rc 1, nothing lands** | rc 0, both land |
| U+1F600 and U+3F600 | rc 1, nothing lands | rc 0, both land |
| U+10FFFF and U+FFFF (bec3b13ba72319e6) | rc 1 | rc 0, both land |
| `c<U+2EFFF>d` (8b42620b23fb5f7e) | decodes to fold-band U+EFFF, which is folded to raw FF: lands `c\xFFd` | lands `c\xF0\xAE\xBF\xBFd` |
| Same archive over a live `c\xFFd`=LIVE | **rc 0, LIVE overwritten with the member's bytes** | rc 0 with and without `-y`: LIVE kept, astral file lands beside it |
| **Realistic case:** `𠮷野家.txt` (repro archive c4f6192c08f2e2c8) over a live `ஷ野家.txt`=LIVE | **rc 0, lands as `ஷ野家.txt` and overwrites LIVE** | rc 0, LIVE kept and `𠮷野家.txt` lands |
| Nested `📁/😀.txt` and `📁/c\xFFd` (7zz-made) | the folder and the file land under `FF 93 81` / `FF 98 80…` names | correct bytes |

`l` shows these names as three U+FFFD chars. `t` and `l` return rc 0 on all three binaries. `e` lands the same wrong bytes as `x`.

The `c<U+2EFFF>d` row is effectively R49-B3's silent loss coming back by a new path. Inside a single archive the r49 byte-key guard catches the collision (rc 1, no loss). Against a live file nothing catches it. This is a break even under the standing convention (`round44-rebreak.md:59`) that ours replaces plain same-name files at rc 0 like `-y`: 7zz with `-y` doesn't touch these live files, because its landed name differs from theirs.

**Reproduce.** `/tmp/rb50/s/r50b1.sh` is standalone and covers the 𠮷 case. `python3 -I /tmp/rb50/s/f2.py` and `f3.py` rebuild the full grid; they use `/tmp/rb50/s/af.py` and the stored-name dumper `/tmp/rb50/s/nm.py`. Fixtures are under `/tmp/rb50/w/<face>/{ours,z23,z25}.7z`.

## Round-49 claims: these hold

- **Store bijection (road 1):** I tried 22 name sets. Ours, 7zz 23 and 7zz 25 store identical names for all of them, and every extract matches 7zz and round-trips through ours. The cases were:
  - `c<U+EFFF>d\xFF`, which stores as `0063 EFEE EFBF EFBF 0064 EFFF`;
  - two band chars back to back, and a band char at the start or end;
  - band-FF-band, and U+EF80 plus the chars just below and above the band;
  - stray bytes (`80`, overlong `C0 80`, lone surrogate, above-U+10FFFF, truncated);
  - U+FFFD and U+FFFF;
  - the r49 pair, and all 128 band chars against all 128 raw bytes;
  - long names (85 band chars, 255×FF, a 63-band-plus-FF mix).

  The only failures in that sweep were the two non-BMP name sets, which are R50-B1.
- **Anti inside a band-named dir (road 2):** the anti archive (254d8af3a4fadd85) removes exactly the raw `D<U+EFFF>/c\xFFd` and keeps `c<U+EFFF>d` and `keep`. That matches 7zz `-y`. 7zz without `-y` prompts and exits rc 255, as the convention expects.
- **`-f IDX` (road 3):** on `r49_lossy_sur` and `r49_lossy_ff_fe` (shas match `SHA256SUMS`), `-f 1` lands exactly the second member with its own bytes (`ED B0 80` / `FE`). Out-of-range indexes refuse rc 1. 7zz has no `-f` and rejects it as rc 7.
- **Argv (road 4):** the raw archive name `p\xFF.7z`, attached `-oo\xFF`, and three raw inputs to `a` (including the pair that collided before the fix) all match 7zz on disk and on `l`/`t` rc.
- **r49 fixtures (road 6):** `l`, `t` and `x` all give rc 0 with identical member sets and shas on all three binaries.

## Deltas I didn't count as breaks

- Split `-o DIR` (two arguments): ours accepts it, both 7zz builds reject it as rc 7. This is an ours extension.
- `a` stores members in argv order; 7zz sorts them. Member order isn't a face.
- Ours `a` can't take a directory input (`cannot read dd: Is a directory`). This is an existing limit, not this class.

I made no changes to the repo. All scratch work is under `/tmp/rb50`.
