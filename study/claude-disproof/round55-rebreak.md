<!-- Banked verbatim from /tmp/sonnet-out/round55-rebreak.md (the re-break run
     at cfc7a1d on merged eb0bfb0; the sonnet's own probe 9/9 digest
     09e1c2e69a16e527). SIX classes bank for round-56: -->

**Verdict: BROKEN.** The round-55 fix (R55-B1..B4) holds on every committed fixture and craft I ran. But I found six new faces where ours differs from both 7zz builds, R56-B1..B6. All six behave the same on the pre-55 binary, so round 55 didn't introduce them; it just didn't cover them. I couldn't save the receipt to `/tmp/rb54/rb55/r56/round55-rebreak.md` because the write was refused at the permission prompt, so it's all below. The crafts and scripts are in `/tmp/rb54/rb55/r56/`: generators `s/mk56.py` and `s/mk56b.py`, runner `s/run56.sh`, wide diff `s/oo56.sh`.

## Identity and probe
- **Commit:** HEAD is `cfc7a1d`, not `eb0bfb0`. It only adds study and receipt files on top of `eb0bfb0`; nothing under `src/` differs, so I measured that.
- **Probe:** 9/9 rows `counts=[0]`, `a4_compound [23,3,3,1760]`. My receipt is `/tmp/fleet-tools/DL/zfleet-DL-cfc7a1d-1797978088.jsonl`, digest **09e1c2e69a16e527**. Its `binary_sha256` is `46241d39a8c7d4e8`, the same binary as the banked `6704d8ef826dbb6a` receipt.
- **Bench lock:** the stamp names `rb47-rebreak PID=880055`, which is not running, so it's stale. Load was 2.25 before the probe.
- **How I ran it:** both 7zz builds (23.01 and 25.01), no `-y`, stdin empty, a fresh output dir for every run.

## The round-55 claim held
- **Committed fixtures:** all 20 `r55_*` fixtures match their pinned checksums. Across 40 runs on the three engines, 27 are identical everywhere, and in the other 13 the two builds disagree and ours matches 23.01.
- **Fixed by round 55:** 11 of my new crafts differed on the pre-55 binary and now match: r3, r4, r10e, r11c, t1, t3, t6–t9 and u5.
- **No regressions:** no craft went from matching to differing between the pre-55 binary and `eb0bfb0`.

## New classes (ours differs from both 7zz builds)
Each one reproduces at umask 000, 022 and 077, on both `x` and `e`.

| class | crafts (sha256 prefix) | both 7zz builds | ours |
|---|---|---|---|
| **R56-B1** Windows symlink data whose target-name or display-name offset is an odd number | `r1_odd_subofs` 362726b4…, `r2_odd_prtofs` 22fd675c… | `Incorrect reparse stream`, rc 2, the raw 28 bytes land as a regular file | lands a real link `s -> tgt` at rc 0 |
| **R56-B2** Windows symlink without the "relative" flag (flags=0), and the junction type (tag `0xA0000003`) | `r5_flags0_rel` cbb7e902…, `r5n_…_nested` 4ce5dd3e…, `r8_junction_rel` 0fcc3bb1… | the link lands pointing at the absolute path `<OUT>/tgt`, also when nested, rc 0 | r5: lands a relative `tgt` link. r8: `Incorrect reparse stream`, raw bytes, rc 1 |
| **R56-B3** WSL symlink type (tag `0xA000001D`) | `r9_wsl` 5f83510b…, `r9d_wsl_nul` 52e51d51…, `r9b_wsl_esc` cefe17d8… | r9 lands `s -> tgt`; r9d lands `s -> tg` (cut at the NUL); r9b is refused as dangerous (23.01 lands nothing, 25.01 lands an empty file) | `Incorrect reparse stream`, the raw bytes land as a regular file, rc 1 |
| **R56-B4** link data of 4096 bytes or more is not treated as a link | `s1_link4096` 0ebf2f0f…, `s3_link4096_dang` 5f0815ed…, `s4_link_noflag_big` 5fd8a010…, `r13_big_rp` d07a2293…, `v_rp_4096` bfe13dd7… | the data lands as a regular file, rc 0. The cutoff is exact: 4095 bytes (unix) and 4092 bytes (Windows) still land a link, 4096 lands a file | unix link: the symlink call fails with "File name too long" and the member is lost (rc 1), or s3 is refused as dangerous. Windows link: lands a 1019- or 2100-character link at rc 0 |
| **R56-B5** folders and links chained through a link that has already landed (the two builds disagree here and ours matches neither) | `t4_dir_through_link` 87dec47b…, `t5_nostream_through` 7eaa1983…, `t10_dir_after_link_deep` f16644d1…, `t2_chain3_linksfirst` 80a49ead… | 23.01 writes through the link; 25.01 keeps the link and refuses each member behind it (errno 20) | t4, t5, t10: creates a real folder where the link belongs, then aborts with `Cannot replace OUT/y`, rc 1, and the link is lost. t2: lands a third, different tree at rc 0 |
| **R56-B6** the replace prompt comes before the dangerous-link refusal (folder `a`, then link `a -> ..`, then `a/x`) | `u3_dir_then_dang_child` c30aedaa… | "Would you like to replace the existing file" prompt, aborts on empty stdin, `a/x` doesn't land | refuses the link as dangerous, keeps going, and lands `a/x` |

**Which classes a real archive can hit:**
- **B5 and B6:** real `7zz a -snl` archives of the same shapes (`real/t4_real` 7e1c1c1f…, `real/u3_real` 26381ba3…) put the folder entries before the link and match both builds. These two classes only appear with a hand-built member order.
- **B4:** Linux 7zz can't create it because symlink targets max out at 4095 bytes. A Windows symlink buffer of 4096 bytes or more is legal.
- **B1, B2 and B3:** these are hand-built Windows symlink buffers.

## Each road
1. **Ordering at depth:** found B5. For t1, t3, t6 and t7 the builds disagree and ours matches 23.01. t8 and t9 match both builds.
2. **Refusal at depth:** found B6. For u1, u2, u4, u6, u7 and u8 the builds disagree and ours matches 23.01. u5 matches both. The same 30 runs differ at all three umasks.
3. **Windows symlink validation:** found B1–B4. These held:
   - out-of-bounds display name (r3, r4)
   - double NUL and a NUL in the middle (r7, r7b)
   - odd name length (r12)
   - a display name that differs from the target name (r6c, r6d)
   - the `\??\` prefixed pair (r6, r6b: builds disagree, ours matches 23.01)
   - the attribute interactions: unix link type plus Windows symlink data, mode 0, regular-file mode, the folder attribute, and damaged data with mode 0
   - astral, lone-surrogate and private-use-band targets, and a damaged buffer under an astral member name
4. **Regression net: clean.**
   - The workspace battery passed 409 / failed 0 / ignored 2.
   - The wide differential against the pre-55 build covered 5,946 runs and found 303 diffs across 66 archives. All 66 contain a link or Windows symlink, and each one traces to an R55-B1..B4 fix. No diff is unexplained.
5. **Stored-link bytes:** the 4096-byte cutoff (B4) is the new face.

## Self-disproof
| claim | attack | result |
|---|---|---|
| the probe measured the claimed binary | compared `binary_sha256` with the banked receipt | survived |
| the differences aren't just wording | the runner compares only the exit code (any nonzero counts as equal) and the landed tree; I also re-checked s1, r9 and r1 directly with `stat` | survived |
| not tied to one route | single-member extraction (ours `-f 1`, theirs `7zz x arc <name>`) on s1, r9, r1, r13 and r5 | survived |
| "differs from both" means the builds agree | my runner tags a row that way even when the two builds disagree. I recomputed with each engine's output path normalized: B1–B4 and B6 have the builds agreeing; B5 and r9b are rows where the builds disagree and ours matches neither | adjusted: B5 relabelled |
| independent of umask | ran the full set at 000, 022 and 077 | survived |
| B5 and B6 occur in real archives | built them with real `7zz a -snl` | refuted: they need a hand-built member order |
| the 4096-byte cutoff is exact | unix 4095 vs 4096, Windows 4092 vs 4096 | survived |
| not a round-55 regression | ran the pre-55 binary on the same crafts | survived: all six already diverged there |
