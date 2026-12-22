<!-- Banked verbatim from /tmp/sonnet-out/round54-rebreak.md (the re-break run
     at f82297c on merged 9d97184; the sonnet's own probe 9/9 digest
     ae3538b47ae19280; the pre-54 disproves; 5436-face wide differential with
     319 movers all linked to B1..B7). FOUR classes bank for round-55: -->

**Verdict: BROKEN.** The round-54 fixes R54-B1..B7 hold on every fixture and route I ran. But I found three new ways the symlink handling still differs from both 7zz builds (R55-B1..B3), and the R54-B8 ordering face is still open, now with cases where the two builds agree (R55-B4). All three new classes behave the same on the pre-54 build, so they predate this round: the round-54 fixes didn't introduce them, they just didn't cover them. I couldn't save the receipt to `/tmp/rb54/rb55/round54-rebreak.md` because the write was refused at the permission prompt, so everything is below. The crafts and scripts are in `/tmp/rb54/rb55/` (generators `s/mk55.py` and `s/mk55b.py`, runner `s/run55.sh`).

## Identity and probe
- **Commit:** HEAD is `f82297c`, not `9d97184`. It only adds study files on top of `9d97184`; nothing under `src/` differs, so I measured that.
- **Probe:** 9/9 rows `counts=[0]`, `a4_compound [23, 3, 3, 1760]`. My receipt is `/tmp/fleet-tools/DL/zfleet-DL-f82297c-1797970499.jsonl`, digest **ae3538b47ae19280**. Its `binary_sha256` is `1c8548a924a2b9a4`, the same binary as the banked `820e051b92935fac` receipt.
- **Bench lock:** the stamp names `rb47-rebreak PID=880055`, which is not running, so it's stale. Load was 1.06 before the run.
- **How I ran it:** both 7zz builds (23.01 and 25.01), no `-y`, stdin empty, umask 022, a fresh output dir for every run.

## New classes (both builds agree, ours differs)

| class | crafts (sha256 prefix) | both 7zz builds | ours |
|---|---|---|---|
| **R55-B1** link targets that point at the link's own folder but aren't written exactly as `.` or `./`: `./.`, `././`, `.//`, `.//.`, `./././`, `.///`, `././.` (top level and nested) | `h_d3` 74fcba70…, `h_d4` 47fd970d…, `h_d5` 74d78583…, `h_d6` 0d438653…, `h_d7` 492762bd…, `h_d8` 45a922cb…, `h_d9` 63ff4b18…, `en_dotdot2` 1da33fd9…; real `7zz a -snl` archive `real/real_dot.7z` 269658ca… | `Dangerous link path was ignored`, rc 2, no link lands | **lands the link at rc 0** on x, e and `-f`. On the real archive ours lands 3 such links, both builds land none. |
| **R55-B2** link target starting with a NUL byte (`\0`, `\0abc`, `\0/etc`, `\0\0`, `\0tgt`, `\0..`) | `i_n1` 4c1d60a6…, `i_n2` 363d6d37…, `i_n4` 19a63f8f…, `i_n5` e6462f43…, `i_n7` 35d3c115…, `i_n8` 261dad62…, `en_nul0` 0b246a3e… | `Incorrect reparse stream`, rc 2, the raw bytes land as a regular file | **nothing lands** ("cannot create symlink … No such file or directory", rc 1), so the member's bytes are lost |
| **R55-B3** damaged Windows symlink data: 1 byte short, cut-off second name, 2 extra bytes at the end, or a wrong length field in its header | `g11_rp_bad_len` 13f33aa5…, `j1_trunc1` 9ce93575…, `j2_trunc_print` 92ec3c75…, `j4_extra` c0f83663…, `j5_hdrlen_big` f0ff7c19…, `j6_hdrlen_small` c049e4b2… | `Incorrect reparse stream`, rc 2, the raw data lands as a regular file | **lands a real symlink `s -> tgt` at rc 0** on x, e and `-f` |
| **R55-B4** (R54-B8, still open) a link member that is also the parent folder of another member | `b4_link_in_linkdir_esc` 83e0c462…, `f11_target_member_parent` b6035fa0…, `c5_link_then_dir` c529a3ee… (x and e), plus `r54_b8_throughsafe` on x | that path lands as the link, and both builds' landed trees are identical | it lands as a real directory and the link is refused. On c5 `e` ours also drops `in`. Over an existing user dir `s` (mode 775), ours changes it to 755 before refusing; both builds leave it alone. |

Causes I found in the source:
- **B1:** `dangerous_stored_link` (`src/cli.rs:2041`) only matches the exact strings `.` and `./`. From measurement, the builds' rule is "a target with no real name in it is dangerous": `./tgt`, `././tgt`, `tgt/.` and `tgt/./` land on all three engines.
- **B2:** the target is cut at the first NUL (`src/cli.rs:2085`), which leaves it empty, and ours never falls back to landing the raw bytes.
- **B3:** `stored_link_face` (`src/cli.rs:1993-2025`) only checks the bounds of the target name. It never checks that the length field matches the data size or that the second name fits.

## Each road
1. **Replace guards: held.** The existing node at a link's path can be a file, dir, live link or dangling link, on x, e or `-f`. In every case ours refuses at rc 1, theirs prompt at rc 255, and the user's node is untouched. One wording slip: on `-f`, an existing dir is reported as "the destination is a hardlink".
   - Two members with the same path in one archive: ours lands nothing, while both builds land the first member. A control with two regular files behaves the same on the pre-53 and pre-54 builds, so this is the existing r49 duplicate-path guard, not a link class.
   - Links in an archive with no data streams match both builds.
2. **Refusal list: held,** apart from B1 and B2.
   - Every face where the builds agree matches. In all 95 faces where the two builds disagree, ours matches one of them.
   - The message text is the same on all three engines: `Dangerous link path was ignored : <name> : <target>`.
3. **Store side: unchanged and not counted** (this is extraction parity only).
   - Adding a dangling link still makes ours fail the whole run, with no archive written. Both builds print a WARNING, skip it, and write the archive at rc 1.
   - Ours `a` also refuses folder arguments.
4. **Regression net: clean.** The workspace battery passed 408 / failed 0 / ignored 2. The wide differential against the pre-54 build covered 5,436 faces and found 319 diffs across 68 archives.
   - Every one of those 68 archives contains a link or Windows symlink, and each diff traces back to an R54-B1..B7 fix.
   - Archives without links had zero diffs.
5. **New shapes: matched both builds.** That covers self-links, two links pointing at each other, a target inside the output tree, links named `.`, `./` or the empty name, and links whose own names contain the special characters from r49/r50.
   - Links named `../esc` or with an absolute name hit the existing round-42 whole-archive refusal.

## Self-disproof
| claim | attack | result |
|---|---|---|
| B1 isn't craft-only | made a real archive with `7zz a -snl` from `ln -s ./.`, `././` and `.//` links | survived |
| B1–B3 aren't tied to one route | re-ran on `-f 1` against `7zz x arc <name>` | survived |
| the differences aren't just the exit code | the runner treats any nonzero exit code as equal | survived: each class differs in what lands |
| the probe measured the claimed binary | compared `binary_sha256` | survived |
| the same-path refusal is a new class | ran the two-regular-files control on the pre-53 and pre-54 builds | refuted, so it's the existing r49 guard and not counted |
| the 13 committed `r54_*` fixtures still hold | checked their shas, then ran them on all three engines | survived: all match, except `r54_b8` on x (that's R55-B4) |
