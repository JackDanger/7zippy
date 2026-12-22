<!-- Banked verbatim from /tmp/sonnet-out/round52-rebreak.md (the re-break run
     at 2263455 on merged acfa9a1; the sonnet's own probe 9/9 digest
     48d022e599889b93; the pre-fix parent disproved at /tmp/rb53/pre-target).
     FOUR new classes bank for round-53: -->

**Verdict: BROKEN.** All four round-52 fixes hold on both 7zz builds (23.01 and 25.01), but the rules around them still differ from 7zz. That makes four new extraction-parity classes, R53-B1 to B4.

The receipt file wasn't written: writing `/tmp/rb53/round52-rebreak.md` was blocked by the permission prompt, so the full receipt is below. All craft scripts, fixtures and logs are under `/tmp/rb53`.

**Baseline**
- **HEAD:** `2263455`, which is `acfa9a1` plus study/ files only. Ours binary `fe88495b82a7bf12`, the same binary as the banked receipt.
- **Probe:** 9/9 rows `counts=[0]`, `a4_compound [23,3,3,1760]`. Receipt `/tmp/fleet-tools/DL/zfleet-DL-2263455-1797956348.jsonl`, digest `48d022e599889b93`. The digest differs from the banked one only because of the head and timestamp.
- **Tests:** `cargo test --workspace --release` passed: 406 passed, 0 failed, 2 ignored. The r47/r48/r49/r50/r52 regression tests pass.
- **Pre-fix build:** parent `65cc471`, built at `/tmp/rb53/pre-target`. An empty 4755 member lands 4755 on it and 755 on ours.

**The round-52 claim holds**
- **B1:** the no-type and other-type files land `0666&~umask` and a regular file stored with mode 0 lands 000, like both builds. A FIFO-typed fixture already in the corpus now matches both builds too.
- **B2:** no setuid, setgid or sticky bits survive.
- **B3:** READONLY in every combination (`0x01/03/07/11/21/23`) lands 444, or 400 at umask 077.
- **B4:** `-f` on a no-main-streams archive exits rc 0.

**R53-B1: a file stored with a directory type word**
- **Fixture:** `/tmp/rb53/r53/c1_ftype.7z`, sha `1e61534d…849c4`.
- **Repro:** `/tmp/rb53/s/r53.sh`.
- **What 7zz does:** a stored directory type always gets owner rwx added, even when the entry is a file.

| member | both 7zz, umask 022 | ours (x, e and `-f`) |
|---|---|---|
| file stored as dir 0644 | 744 | 644 |
| file stored as dir 0 | 700 | **000** |
| file stored as dir 0500 | 700 | 500 |

- **Cause:** `stored_attr_mode` (`src/cli.rs:1883`) accepts the directory type but skips that step.

**R53-B2: directory entries use the wrong type rule**
- **Fixture:** `/tmp/rb53/r53/c2_dtype.7z`, sha `0bbf264d…4a32`.
- **What 7zz does:** a dir type gets owner rwx added. A regular-file type gets the stored mode with nothing added. Any other type gets no chmod at all.
- **Ours:** `apply_dir_entry_mode` (`src/cli.rs:1658`) treats any non-zero type as a directory.

| dir entry (stored as) | both 7zz | ours |
|---|---|---|
| regular 0644 | 644 | 744 |
| regular 0 | **000** | 700 |
| FIFO 0755, at umask 002 | 775 (no chmod) | 755 |

- **Nested case:** `/tmp/rb53/r53/c5_nest.7z`. Both builds land a regular-typed 0555 dir as 555, so the file inside can't be written and they exit rc 2. Ours lands the dir 755 plus the file, rc 0.

**R53-B3: symlink members land as regular files, including in real archives**
- **Real archive:** `/tmp/rb53/real/snl.7z`, sha `ca904bff…6534c`, made by `7zz a -snl`. Both builds land `d/lf -> f` and `ld -> d` as symbolic links. Ours lands 1-byte regular files holding the link target, on x, e and `-f`.
- **Unix craft** (`l1_links.7z`):
  - Both builds land the safe relative link as a link.
  - Both refuse `../outside` with "Dangerous link path was ignored" and exit rc 2.
  - Ours writes every link as a plain file, rc 0.
  - The two builds disagree with each other on the absolute and `../tgt` rows, so I didn't count those.
- **Windows craft** (`l4_wsym.7z`): a Windows symlink reparse buffer lands as `ws -> tgt` on both builds and as a regular file on ours.
- **Prior coverage:** nothing in `STATUS.md` or `study/` mentions stored symlinks or reparse points.
- **Security:** a fix needs 7zz's dangerous-link refusal at the same time as the link landing, or it opens a path-escape hole.

**R53-B4: a reparse attribute with bad data**
- **Fixture:** `/tmp/rb53/r53l/l3_reparse.7z`, sha `e0b17653…c8ba`. A member with attribute `0xffffffff` hits the same path.
- **Result:** both builds land the bytes but print "Incorrect reparse stream" and exit rc 2. Ours exits rc 0 with no message.

**Roads with no extraction class**
- **Road 1:** partly-defined attribute vectors match both builds at all three umasks.
- **Road 2:** a full mode grid round-trips identically through all three binaries. The only stored-word gap is the known N1 (ours doesn't set READONLY on files without owner write).
- **Road 3, store side only, not counted:** these two came up and the lane may want them.
  - `7zippy a arc tree` exits rc 1 with "Is a directory"; both 7zz builds archive the whole tree.
  - With one unreadable operand, ours aborts the whole run and writes no archive; 7zz warns, skips it, and writes the rest.
- **Road 4:**
  - `-f` gives the same result as x on every craft.
  - Out-of-range indexes exit rc 1.
  - Mode-0 duplicates stay on the standing K2 refusal.
  - Overwriting a mode-000 live file follows the standing N2 replace rule.
  - No mask leaks.
- **Road 5:** the wide differential, new vs pre-fix (4,110 faces at umask 022, `/tmp/rb53/s/oo53.sh`), moved 93 faces. All are permission-only changes inside the intended B1/B2 set or my own link crafts. No bytes, exit codes or trees moved.

**Self-disproof checks**

| claim | how I attacked it | result |
|---|---|---|
| R53-B1 | fresh rerun in `/tmp/rb53/D`, read with `stat` | holds: ours 644, both builds 744 (`-f` also 644) |
| R53-B2 | same fresh rerun | holds: ours 744, both builds 644 |
| R53-B3 | `stat -c %F` on the real archive and the Windows craft | holds: ours "regular file", both builds "symbolic link" |
| R53-B4 | fresh exit-code rerun | holds: ours rc 0, both builds rc 2 |
| a later commit already fixed it | `git log HEAD..origin/main -- src` | holds: no later commits touch src |
| the probe ran the banked binary | compared `binary_sha256` | holds: `fe88495b82a7bf12` both times |
