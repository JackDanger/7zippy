<!-- Banked verbatim from /tmp/sonnet-out/round47-rebreak.md (the re-break
     run at 455f65f, receipt digest ecee43a42f116b39). NOTE the class
     renumbering: the sonnet tagged its own finds R48-B1/B2/B3 — but the
     in-flight round-48 is the attrs round (stored & ~umask, PR #260),
     already merged-sha'd separately — so the ledger records the sonnet's
     three classes as R49-B1 (lossy same-destination guard), R49-B2 (the
     CLI argument band-escape round) and R49-B3 (the a-face fold
     collision — the silent data-loss one, highest priority). The
     "Face 5" mode divergence IS the in-flight round-48. The cannot-land
     macos face is NOT a Linux defect (the loop image probe: both engines
     skip identically on a strict-UTF-8 filesystem; only the rc differs,
     the standing) — it parks as a macos-7zz measurement, not a round. -->

## Verdict: BROKEN (three new classes)

The round-47 fix itself holds. Lone surrogates no longer make an archive refuse, and the `EF80..EFFF` un-escape works on every extract route I tried. The three breaks sit next to it: one guard still compares lossy names, and the command-line and encode paths never un-escape.

**Battery reproduced:** 9/9 rows `counts=[0]`, `a4_compound [23, 3, 3, 1760]`. Receipt `/tmp/fleet-tools/DL/zfleet-DL-455f65f-1797926803.jsonl`, digest `ecee43a42f116b39`. HEAD is 455f65f, which only adds study files on top of 3a5edfd (no `src/` change). Binary sha256 `e572be6f…2c11`.

### R48-B1: the "same destination" guard compares lossy names
- **Where:** `src/cli.rs:2067` builds its key with `to_string_lossy()`. The same lossy key also appears at `:2838` and `:2917`.
- **Effect:** two different raw names that both render as `U+FFFD` count as one destination, and the whole extract refuses.
- **Repro:** `r48_lossy_sur.7z` (sha `09b972df…d07b`) holds lone `D800` and lone `DC00`. `r48_lossy_ff_fe.7z` (sha `239b4b39…b800`) holds `[EFFF]` and `[EFFE]`.
- **Measured:** on x and e, both 7zz builds land both files at rc 0. Ours is rc 1 and lands nothing. An archive 7zz itself writes (`a -mx0` of 9 raw-named files) fails the same way. `t` is rc 0 on all three, because only extraction runs the guard.

### R48-B2: command-line paths stay band-escaped
- **Where:** `src/cli.rs:329` escapes every argument into a `String`, though its comment says the raw form is kept for paths. Only `a`'s input files get un-escaped.
- **Archive path:** `l/t/x/e` on `p\xFF.7z` are rc 1 on all four verbs ("No such file", because the path became `p\xEE\xBF\xBF.7z`). 7zz opens it at rc 0.
- **`-o o\xFF`:** ours lands in `o\xEE\xBF\xBF/`.
- **`a q\xFF.7z`:** ours writes `q\xEE\xBF\xBF.7z`.
- **Next in line:** the zero-name alias code (`:1118`) and the split-archive check (`:1218`) are also lossy on the archive name. They'll matter once the open is fixed.

### R48-B3: `a` can silently archive the wrong file's bytes
- **Mechanism:** a file whose valid UTF-8 name decodes into the band (`EE BF BF` = U+EFFF) gets folded to byte `FF`. 7zz escapes it per byte (`EFEE EFBF EFBF`), so it round-trips.
- **Alone:** ours `a` fails rc 1 ("cannot read \xFF").
- **Next to a `\xFF` file:** ours is **rc 0**, but both members have CRC `7a6c86f1`, which is crc32 of the `\xFF` file's content `one`. The other file (`six`, crc `431726fb`) is never archived. That's silent data loss (`b3.7z` sha `4a8ab5c1…9b13`).

### Faces that held (byte-identical landed sets on all three engines)
- **Face 1, band edges** (x/e/t/`-f`, `f1.7z`): band char at the start or end of a name, band-only names, U+EF01/EF2F/EF00/EF7F staying as 3-byte UTF-8, U+EF80 becoming byte `80`, and band chars inside directory names.
- **Face 3, mixed names** (`a\b` + band + surrogate, x/e/`-f 0,1,2,4`).
- **Face 4, r47 fixtures:** all six match SHA256SUMS. `t` is rc 0 on all three, and x matches.
- **Face 6, no-streams:** the `.\` and `d\` aliases match. `X/..` fails in ours (7zz lands `X/_`) even with plain ASCII names, but that refusal has been on record since rounds 29/43/44.

### Face 5: the mode divergence is wider than banked
Ours ignores the stored mode for **files** and always lands `0666 & ~umask`. 7zz lands the stored mode masked by umask: 600 stays 600, 000 stays 000, the suid bit is dropped, and Windows READONLY becomes 444. Directory modes already match. So ours diverges at **every** umask (002/022/077) for any stored file mode other than 644. The round-47 receipt saw parity at 022/077 only because its members were stored as 644 (`r48_modes.7z`, sha `24f3d821…2754`).

### R49-B1: refused names (what this box can show)
I mounted a strict-UTF-8 ext4 loop image with sudo as a stand-in for APFS, then unmounted and deleted it. On it, Linux 7zz 23 and 25 **skip** every refused name, just as ours does: the landed sets matched on all 10 runs. Only the rc differs (theirs 2, ours 1, the standing convention). So 7zz has no general fallback when a filesystem refuses a name, and what it lands on macOS must come from that build's own name conversion. That needs a macOS 7zz run to measure.

### Display only (not extraction)
In `l`, 7zz prints the un-escaped raw bytes. Ours prints the stored band form, and renders lone surrogates as `EF BF BD`×3.

### What was and wasn't saved
- **Not saved:** the receipt `study/claude-disproof/round47-rebreak.md` was refused at the permission prompt.
- **Copied, untracked:** before that, I copied the two tools into `study/claude-disproof/`: `round47-rebreak-craft.py` (writes 7z files with arbitrary UTF-16 names) and `round47-rebreak-run.sh` (runs all three engines and prints the landed shapes). Delete them if you don't want them there.
- **Scratch:** the craft fixtures are under `/tmp/rb48/fx` and `/tmp/rb48`.
- **Nothing committed:** I didn't commit anything or touch `7zippy` or `7zippy-p19`.

If you allow the write, I'll save the full receipt with every table and the disproof rows.
