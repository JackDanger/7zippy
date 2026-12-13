# Round-10 re-break: extract-idx CRC ladder

**Verdict: BROKEN.** The round-10 build (main at c0786c2, `cargo build --release` at 02:11) rejects pristine archives that 7zz accepts. That is the one failure class this rule forbids, and it also breaks C1, C3 and C4 on the archives I could still read. Only the C2 refusal on the late-code probe points survived. I changed nothing in the repo. Probe files are in `/tmp/hunt/r11`.

The seam hunts you listed in items 2–4 (two corrupt members, a corrupt-first member, flat-LZMA1 clip windows, `-f` range grids) were not run. The pristine-archive false positive made every LZMA1 and s2-family grid unreadable, so I stopped at the confirming probes. Item 1 is only partly re-run: the s1 grid and the C2 probe points were re-run, but the s2 and a6 grids can't be, because ours refuses their pristine archives.

## F1 — false positives on pristine archives (BROKEN)

The failures are on archives I did not corrupt. `t` on each of these gives an error from ours and `Everything is Ok` from 7zz:

| Archive | Ours | 7zz |
|---|---|---|
| `/tmp/hunt/r9/a6.7z` (LZMA1 d=1m, solid) | `truncated input: expected 1 byte` | OK |
| `/tmp/hunt/s2.7z` (LZMA2:16, solid) | `truncated input: expected 1 byte` | OK |
| `/tmp/hunt/r9/b3_lzma1.7z` | `truncated input: expected 1 byte` | not run |
| fresh `7zz a -m0=lzma:d=1m -ms=on n1.7z /tmp/hunt/r9/src` (byte-identical to `a6.7z`, by `cmp`) | same error | OK |

- **Old comparison build:** I built 5303ba5, the commit before round-9's tip, into `/tmp/hunt/r11/old`. It uses today's sibling crates, so it isn't a pure old-world build. It passes `a6.7z` and `s2.7z` (`Ok: src`, `Ok: src2/b1.bin`). So the LZMA1 and s2 refusals are new in round-10.
- **Fresh-archive sweep:** I generated 60 pristine archives with `7zz a` across lzma and lzma2 settings, solid and non-solid, over random, text and low-entropy inputs. 7zz accepts all 60.
  - The round-10 build rejects 7 of 60. These are `lzma:d=64k` solid (550310 B), `lzma2` and `lzma2:d=1m` solid on 3 files, and `lzma2:d=1m` solid on 8 files.
  - The old build rejects 2 of 60, and I didn't map those. With the caveat above, the old-build LZMA2 rejections may come from the sibling crates rather than 7zippy.
- **Preserved repros:** `/tmp/hunt/r11/fp_lzma1.7z` and `/tmp/hunt/r11/fp_lzma2.7z`. They were built from `q3` (70000 B), `q4` (300000 B) and `q5` (1.5 MB) in `gen/in` using `7zz a -m0=lzma:d=64k -ms=on` and `-m0=lzma2 -ms=on` (the repo's `7zz` helper wasn't needed).
  - `fp_lzma1.7z`: the old build extracts all three files in full. Ours writes nothing and reports `truncated input: expected 1 byte`.
  - `fp_lzma2.7z`: both builds fail on `q5`. It stops at 1143047 of 1500000 bytes with `corrupted LZMA2 chunk: range coder stream-end state is not zero`.

On the LZMA1 repro the failing check is probably the new late-code or end rule, since it is new and LZMA1-only. I didn't read the source, so that is an inference.

## F2 — C3 and C4 not closed (BROKEN)

These follow from F1, since the archives can't be read. They show the delivered prefix is still missing.

- **C3 LZMA1-solid `a6.7z`, flip 50663:** 7zz delivers `p0.bin` (70000 B) and `p1.bin` (139283 B), rc=2. Ours delivers nothing, rc=1. The same pattern appears at flips 646393 and 646394, where 7zz delivers all six files and ours delivers none.
- **C3 AES chains:** `b2.7z` and `b3.7z` are pristine-clean under `-ppw`, so they are not caught by F1. I did not re-run their 104/107/105 grids.
- **C4 `x -f IDX`:**
  - `d1.7z` idx5: 19978 B vs 7zz 19978 B. Parity, rc 1 vs 2.
  - `d2.7z` idx5: 19999 B vs 19999 B. Parity.
  - `f1.7z` idx4: ours writes nothing, 7zz writes `b4.bin` at 160241 B. **Not closed.**
  - `g1.7z` idx4 (`-pr7pw`): ours writes nothing, 7zz writes `f2.bin` at 19603 B. **Not closed.**
  - Both failing cases print `truncated input: expected 1 byte`.
- **Full extract of `f1.7z`:** ours rc=1 with no files. 7zz rc=2 with `b0` 150000, `b1` 0, `b2` 90000, `b3` 0 and `b4` 160241. In round-9, ours at least delivered `b4` at 160327.

## F3 — C1 not closed

I re-ran the s1 grid with `sw4.py s1.7z - 29200:29830:3` (210 offsets). Three divergences remain:

| Flip | Ours | 7zz |
|---|---|---|
| 29695 | 19968 B | 19961 B |
| 29737 | 19993 B | 19994 B |
| 29752 | 19981 B | 19982 B |

Flip 29695 is the same residual round-9 reported, so it is unchanged. The offsets 29737 and 29752 are ±1 byte rows. I didn't check whether they are new, because I don't have a clean round-9 grid for those offsets. The s2 stride-7 grid and the f1 flip at 196069 were not testable.

## What survived

- **C2 on s1 and s3n3:** flip 29797 produces no divergence on either. `sw4.py` compares rc as zero versus nonzero, and in both tools it is nonzero.
- **False positives on corrupted inputs:** none. Everything in F1 came from pristine archives, so the s1 grid showed no case of ours failing where 7zz succeeds.
- **C2 LZMA1 (`a6.7z` flips 646393 and 646394):** both are refused with rc=1, but ours delivers nothing where 7zz delivers all files. That is a shape divergence, not a C2 pass.

## Ledger

| Claim | Command | Result |
|---|---|---|
| Pristine `a6.7z` opens | `7zippy t /tmp/hunt/r9/a6.7z` | refuted: `truncated input: expected 1 byte`, while `7zz t` says OK |
| Pristine `s2.7z` opens | `7zippy t /tmp/hunt/s2.7z` | refuted, same error |
| Fresh LZMA1 and LZMA2 archives pass | 60-archive generation loop | refuted: 7 of 60 rejected |
| Old build is not the cause | same loop on 5303ba5, current siblings | partly: LZMA1 failure is new, LZMA2 failure is not |
| C3 a6 prefix parity | `python3 -I sw4.py r9/a6.7z - 50663:50664:1 a6pt` | refuted: ours `None` for p0 and p1, 7zz 70000 and 139283 |
| C4 `-f` on f1 and g1 | `x -f 4` against `7zz x … <name>` | refuted: no file against 160241 and 19603 B |
| C4 `-f` on d1 and d2 | same | survived (parity) |
| C1 s1 grid | `sw4.py s1.7z - 29200:29830:3 s1grid` | refuted: 29695, 29737 and 29752 diverge |
| C2 tail flip 29797 | `sw4.py` on s1 and s3n3 | survived |

Verdict line: **BROKEN.**
- F1: false positives on pristine LZMA1 and LZMA2 archives.
- F2: no delivered prefix on `a6.7z`, `f1.7z` and `g1.7z` (full `x` and `-f IDX`).
- F3: residual s1 stop-point rows at 29695, 29737 and 29752.

The fix to try first is the rule that raises `truncated input: expected 1 byte` on a clean stream. Once pristine archives pass, the s2 and a6 grids and the seam hunts in items 2–4 can be run.
