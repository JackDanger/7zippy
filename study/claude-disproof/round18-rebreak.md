# Round-18 re-break, fifteenth pass: BROKEN

B1, B4 and B5 held. B2 and B3 did not close. The B2 band has sibling holes, and B3 only holds for single-coder folders. All findings were reproduced against 7zz 23.01 and 25.01, and both versions agree on every row below. `/tmp/e18` is the working directory. I changed no repo files. I built a temporary worktree for the r17 control and removed it afterwards.

## What survived

| # | Claim | Attack | Measured |
|---|---|---|---|
| S1 | B1 closed (density) | `/tmp/e18/sweep.py`: 10 generators × 28 sizes (0–10000) × 4 seeds, plus member-count builds (2/3/8/33/64) at 6 seeds. The generators are uniform, dense, tail-margin targets, jumps straddling 64-byte boundaries, `02`/`06` short-value bytes, arm/arm64 words, near/far clusters, truncated trailing operands (<4 bytes), `e8` runs and zero runs. Each case is written by `ArchiveBuilder::add_bcj2_file`, then extracted by 7zz 23, 7zz 25 and ours, with `x` bytes and `t` rc compared. | 6 seed-sets × 1220 jobs (about 7,300 cases): **0 bad** |
| S2 | B1 large | `big.py`: 65535–2,097,152 bytes, multi-member up to 3 × 1 MB | 160 jobs, 0 bad |
| S3 | B1 relat-limit | `relat.py`: rel32 values at ±2^24/2^25/2^26 ±2, ±2^31, 0/±1, and 0f 8x forms | 127 jobs, 0 bad |
| S4 | The sweep can catch B1 | Same sweep against a build of the r17 commit 5ddb2c7, since r18 had nothing to catch | **223/1220 bad**, 7zz "Data Error" and ours "CRC failed". The 0 on r18 is real. |
| S5 | B4/B5 | `bcj2.py` (c1–c10, incl. the doubled c4/c10) | tot 20, bad 0, 10× `bytes-equal True` |
| S6 | K2 / K1 standing sets | `a4.py` (2894 cases) | bad 1760, the same as `/tmp/e17/a4.out`. By flag: 1119 `WORD+CRCTAIL` and 641 `WORD`. **0 NOUNSUP** |
| S7 | Per-member composition | `a4pm.py` (2894 cases) | `Counter()` empty, **0 violations** |
| S8 | Pristine | `/tmp/r14/pristine12.py 130` | `DONE 130 archives; bad rows 0` |
| S9 | a9 residue | `a9.py` | 144 cases, 12 bad. All 12 are `06f10701` (the AES-prompt rows), so the ledger's "6 AES rows × x/t" holds. |

## What broke (all new)

**R1: Swap2/Swap4 with any props blob lands CRC-FAILED instead of Unsupported Method (B2 not closed).**
- `dispatch_props_are_foreign` (`src/pipeline/dispatch.rs:35`) has no arm for `[02 03 02]` or `[02 03 04]`.
- Repro: `python3 /tmp/e18/inf/rep.py swap` forges folder 3 of a 6-folder archive (so folder 2+). The archives are `/tmp/e18/swp020302.7z` and `swp020304.7z`.
- The 7zz x and t lines for 23 and 25 are `ERROR: Unsupported Method : f3`. Ours prints `CRC FAILED: f3 ... 7zippy: CRC failed: file 3 (streamed decode of folder 3)`.
- In `pf2.py`, every non-empty props mode (keep, z1, five, lz2, nine, ff3, one4, big) fails the same way on both folder 0 and folder 3. In chained and BCJ2 folders the same forge also drops all the members of the forged folder on `x`: 7zz delivers 6 files, ours 0.

**R2: An absent or empty props blob on Delta, LZMA, LZMA2 or PPMd lands Data/CRC instead of Unsupported Method (B2 not closed).**
- The band deliberately exempts empty blobs ("stays the constructor's own default").
- Repro: `rep.py ppmdempty`. All four IDs are Unsupported on 7zz 23 and 25. Ours says:
  - PPMd: `CRC failed: file 3 ... written 00000000`
  - LZMA: `range coder error: distance 1644 exceeds available window`
  - LZMA2: `LZMA2 end marker before the declared size`
  - Delta: `decoded output is 6741 bytes, sub-stream needs more-bytes`
- Same on `x` and `t`, and in chained folders (`pf3_bcjlzma.out`, e.g. `(0,'lzma','drop',NOUNSUP)`).
- In a10, the NOUNSUP rows drop from r17's 42/48/42/42 to 30/36/36/36 for ids 030101/030401/21/03, but 12 each remain at `(id, kp=False, slot 0)`. That is the same empty-blob exemption.

**R3: PPMd with a width-valid but value-invalid 5-byte blob (order 93 > 64) lands CRC-FAILED.**
- Evidence: `pf2` row `ppmd keep/five/big`, and a10 `('lz','030401',True,0,…) NOUNSUP`.
- The band checks width only, never the PPMd order or memory range.
- This is the band's value half. Its docstring says "PPMd takes exactly one byte", but the code checks 5.

**R4: A new over-refusal. LZMA props of 6–12 or 14–20 bytes extract fine in 7zz and are refused by ours.**
- The band is `props.len() != 5 && != 13`.
- Repro: `/tmp/e18/inf/rep2.py` takes the genuine 5-byte LZMA props `5d00600000` and appends N zero bytes.
- Result for every total length 6–12 and 14–20: 7zz 23 and 25 `t` rc 0, and `x` gives 6 files rc 0. Ours: `Unsupported Method : f3 / unsupported method [3, 1, 1] (LZMA)`, rc 1, 5 files.
- Controls: 5 and 13 bytes pass on all three tools.
- This one is not a class mismatch. It is a valid-by-7zz archive that ours now refuses, and the band created it.

**R5 (minor): AES id with a 9-byte props blob lands CRC-FAILED while 7zz says Unsupported Method.**
- Evidence: `pf2` row `aes nine`.
- The band docstring says the "AES family takes no props blob", but the code has no AES arm.

**R6 (B3 not closed): in a two-coder folder, a real filter or Copy ID in the LZMA2 slot drops the member and tags it CRC FAILED.**
- Repro: `python3 rep3.py bcjlzma 2 0 bcj e0`, archive `/tmp/e18/repro_r7_bcj_in_lzma2_slot_chain.7z`. The folder is `[LZMA2, BCJ]` with coder 0 forged to BCJ and no props. `bcj drop` and `copy e0` behave identically.
- 7zz 23 and 25 `x`: `ERROR: Data Error : f2` and `f2` is written at 28426 bytes.
- Ours `x`: `CRC failed: file 2 (streamed decode of folder 2): header 8ba8b194, written 00000000`. `f2` is absent.
- Ours `t`: `CRC FAILED: f2`.
- This is exactly what B3 claimed closed ("no drop, no CRC tagging"). It holds for single-coder folders (`pf2` shows no BCJ rows) but not for chains.

**R7 (same class, BCJ2 folders): a Copy, bzip2, deflate, delta, bcj or lzma ID on a BCJ2 sub-stream coder drops the member.**
- Repro: `python3 rep3.py bcj2 1 1 copy drop`, archive `/tmp/e18/repro_r8_bcj2_subcoder_copy_slot.7z`.
- 7zz `x`: `f1` is delivered at 540 bytes with `ERROR: Data Error : f1`.
- Ours: `f1` is absent, with `CRC FAILED: f1 ... LZMA backend error: invalid header`.
- `pf3_bcj2.out` shows the same sets for slots 0–2 (about 70 FILES groups, all 7zz 4 files vs ours fewer).

**R8 (mirror of R6): a failing outer coder in a chain writes a full-size garbage member where 7zz writes nothing.**
- Repro: `python3 rep3.py bcjlzma 0 1 bzip2 drop`, archive `/tmp/e18/repro_r6_chain_outer_bzip2_garbage_member.7z`.
- 7zz `x`: `f0` is not created, with `Data Error : f0`.
- Ours: `f0` is written at 30004 bytes with CRC 623b8af7, versus the true CRC FC21412B. 4253 bytes differ from the original: it is the LZMA2-stage output, not the BCJ-decoded data. Ours also reports `bzip2 ... decompression not finished`, rc 1.

## Observation, not a break

`7zippy a -mf=BCJ2` is not implemented in the CLI. It exits with `not yet implemented: method; supported -m methods: copy, lzma, lzma2, deflate, deflate64, bzip2, ppmd` (`/tmp/e18/cli.py`: 180/180 WRITEFAIL, 0 archives with BCJ2). B1's "write path" is therefore the library `ArchiveBuilder::add_bcj2_file` only. The repo's "ONE PRODUCTION PATH" rule would want that said explicitly, and the old `bcj2.py` "ours-write" lines never exercised it.

## Disproof rows

| D | Claim | Attack | Result |
|---|---|---|---|
| D1 | B1 closed, any density | sweep, big, relat, plus the r17 control | survived (0 of ~7,590 bad; control 223 bad) |
| D2 | B2 closed (all valid IDs with foreign props refuse Unsupported) | `pf2.py` over 21 ids × 10 props modes × folders 0 and 3; `rep.py swap` and `ppmdempty`; `rep2.py` | **refuted** (R1, R2, R3, R4, R5) |
| D3 | B3 closed on `x` and `t` | `rep3.py` on bcjlzma, bcj2 | **refuted for chain and BCJ2 folders** (R6, R7). Holds single-coder. R8 is a related divergence. |
| D4 | B4, B5 | `bcj2.py`: 20 cases, bad 0 | survived |
| D5 | K1/K2 sets | `a4.py`, `a4pm.py`, `a9.py` | survived (0 NOUNSUP; 0 per-member violations; a9 residue is AES-only) |
| D6 | Pristine | `pristine12.py 130` | survived |

The fork/one lane (`one.py`) was not re-run separately. The 2208-case K1 grid was approximated by `a10.py` and `a4.py`, not re-run on its own script.

## Suggested fix targets

- Add Swap2/Swap4 and AES-with-props arms to `dispatch_props_are_foreign`.
- Drop the empty-blob exemption for Delta, LZMA, LZMA2 and PPMd. 7zz refuses all of them.
- Accept LZMA props of 5 bytes or more, not just 5 or 13.
- Add a PPMd value check (order 2–64, memory range).
- Extend the B3 write-then-trim path to the multi-coder chain walk and the `decode_bcj2_folder` route. Cap the delivered end at the last stage's real output.

**Verdict: BROKEN.** The classes are B2-sibling (R1–R5) and B3-chain/BCJ2 (R6–R8).
