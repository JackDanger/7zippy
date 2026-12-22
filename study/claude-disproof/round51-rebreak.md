<!-- Banked verbatim from /tmp/sonnet-out/round51-rebreak.md (the re-break run
     at d02945e on merged fea2a63; the sonnet's own probe 9/9 digest
     96451e94eaf69aa8; regressions disproved against a built pre-fix parent).
     FOUR new classes bank for round-52: -->

**Verdict: BROKEN.** Round 51's literal face holds: a stored `S_IFREG|0` lands `000` on both members, on x, e and `-f`, at all three umasks, on both 7zz builds. But the fix overreached and regressed a neighbouring face (R52-B1), and widening the attr grid turned up three more classes where ours disagrees with both builds.

The full receipt didn't make it to disk: the write to `/tmp/rb52/round51-rebreak.md` was refused by the permission prompt. Everything it would contain is below. The craft scripts and fixtures are all under `/tmp/rb52`.

**Baseline**
- **HEAD:** `d02945e`, which is `fea2a63` plus study/ files only. Ours binary `06bb2d4e5086d56c`, the same binary as the banked receipt.
- **Probe:** 9/9 rows `counts=[0]`, `a4_compound [23,3,3,1760]`. Receipt `/tmp/fleet-tools/DL/zfleet-DL-d02945e-1797950362.jsonl`, digest `96451e94eaf69aa8`.
- **Tests:** `cargo test --workspace --release` passed: 404 passed, 0 failed, 2 ignored.
- **Pre-fix build:** parent `180e177`, built from an export at `/tmp/rb52/pre-target`.

**R52-B1: the flag is set but the stored type isn't a regular file — a regression caused by `fea2a63`**
- **Fixture:** `/tmp/rb52/r52/b1_notype.7z`, sha `836cc70a000b346a5739874e49d71964a64e78a4cbd41d5b3824047ba837c6db`.
- **Repro:** `/tmp/rb52/s/r52.sh` builds this and the B2–B4 fixtures and runs every face.
- **What 7zz does:** with the 0x8000 flag set, it applies the stored mode only when the type is a regular file or a directory. Anything else, including a high word of 0, counts as "no mode" and lands `0666&~umask`.

| member (raw attr) | both 7zz, x/e @022 | ours `fea2a63` | ours `180e177` |
|---|---|---|---|
| `0x00008020` (high word 0) | 644 | **000** | 644 |
| `0x00008000` | 644 | **000** | 644 |
| `0x01c08020` (permission bits only, no type) | 644 | 700 | 700 |
| fifo `0o010644`, measured @002 | 664 | 644 | – |

- **Cause:** both routes check only the 0x8000 flag (`src/cli.rs:1870-1873` for `-f`, `src/cli.rs:3042-3044` for the streamed route). Round 51 copied the `-f` route's rule into the streamed route, but `-f` was already wrong on this face.

**R52-B2: setuid, setgid and sticky bits survive extraction**
- **What 7zz does:** masks the stored mode to `0777`.
- **Crafted fixture:** `b2_special.7z`, sha `84d455e6…`.
- **Real archive:** `/tmp/rb52/B/z25.7z`, sha `47cfd48f906a9e1235c4adf23b2568abc883a3b794275e5b2ce0d2d6f392c66e`, made by 7zz 25 `a` from an ordinary tree with chmod-4755 files.
- **x/e:** an empty 4755 member lands **`4755`** on ours; both builds land `755`. A `1755` member lands `1755`. On non-empty files the kernel happens to clear setuid when ours writes the data, which is why some rows look right.
- **`-f`:** keeps every special bit (`4755`, `2755`, `7755`).
- **This one is security-relevant:** ours creates setuid executables from an archive, and neither 7zz build ever does.
- **Cause:** `& 0o7777` at `src/cli.rs:1873` and `src/cli.rs:3044`.

**R52-B3: Windows READONLY without the unix flag is ignored**
- **Fixture:** `b3_winro.7z`, sha `3dcae527…`. Attrs `0x01`/`0x21` with no 0x8000 flag, which is what Windows 7-Zip writes.
- **Result:** both builds land `444` (`400` at umask 077); ours lands `0666&~umask` on every face.

**R52-B4: `-f` fails on any archive with no main streams**
- **Fixture:** `b4_nostreams.7z`, made by `7zz a` from an empty file plus a dir. Sha `a1285f55…`.
- **Result:** `-f0` and `-f1` exit rc 1 with "archive has no main-streams info". Ours x, and `7zz x arc empty.txt`, both land the entries fine.

**Faces that held**
- **Roads 1 and 3:**
  - Odd permission bits (100, 010, 001, 111, 200, 444), all on regular-file members.
  - Dirs at stored 0, 0100, 0500, 0555, 1777, 2755 and 7777; the rule "stored | 0700, masked to 0777, minus umask" holds.
  - READONLY combined with the unix flag, and partially defined attrs.
  - Mode-0 members with astral, lone-surrogate, band and nested names, including replacing a live `000` file.
  - Duplicate names under mode 0 hit the standing K2 guard, which is expected.
- **Road 4:**
  - Fixed vs pre-fix differential (`/tmp/rb52/s/oo52.sh`): 4002 faces, 426 diffs, across 72 archives.
  - 71 of the 72 contain a zero-permission member, which is the intended change. The 72nd is the B1 fixture itself.
  - No other standing row moved.
- **Road 5:** `r51_si.7z` stores `0x80008021` per member, byte-identical to a fresh `7zz a -si` build.

**Notes on the a-side (road 2)**
- **N1:** for a `444` file, ours stores the low word `8020` where 7zz stores `8021` (7zz sets READONLY when there's no write bit). This affects the stored bytes only, not what lands on Linux.
- **N2:** ours `a` stores `d555/in` as just `in` and refuses directory operands. I couldn't find this in STATUS.md, so it needs triage.

**Disproof rows**

| claim | attack | result |
|---|---|---|
| B1 is a regression from `fea2a63` | built `180e177` and landed the same fixture | survived: pre-fix 644, HEAD 000 |
| B2 happens on real archives, not just crafts | `v7zz a` of a chmod-4755 tree, then extract | survived: `4755` on x/e and `-f` |
| B4 happens on real archives | `7zz a` of an empty file plus a dir, then `-f0` | survived: rc 1 |
| the binary I measured is the banked one | `binary_sha256` in my probe vs the banked receipt | survived: `06bb2d4e5086d56c` both |
| no other standing row got masked | every differential mover checked by stored attr | survived: 71 of 72 are mode-0; the 72nd is B1 |

I committed and pushed nothing.
