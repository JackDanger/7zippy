**Verdict: BROKEN (1 class).** The pristine 130-archive loop itself is clean, but ours refuses valid 7zz LZMA1 archives whose `lc+lp > 4`, so the "refuses NOTHING" claim fails.

Binary: `target/release/7zippy` built at b46dcec. xzippy is the path dep `../lazippier` at a3fde93 (round-13). 7zz is 23.01 and 25.01 (vendor/bin).

## BROKEN class: pristine LZMA1 with `lc+lp > 4` is refused (7zz rc=0 on both versions)

```
for m in lzma:lc=4:lp=4 lzma:lc=4:lp=1 lzma:lc=3:lp=2 lzma:lc=8:lp=0 lzma:lc=0:lp=4 lzma:lc=4:lp=4:eos=on:
  7zz a -y -m0=$m -ms=off a.7z f ; 7zz t (23.01) ; 7zz t (25.01) ; 7zippy t
lc=4:lp=4        zz=0 zz=0  ours=1  "LZMA backend error: corrupted input data (LZMA2:4) — LZMA2 chunk props lc+lp must be at most 4, got 4+4"
lc=4:lp=1        zz=0 zz=0  ours=1  "... got 4+1"
lc=3:lp=2        zz=0 zz=0  ours=1  "... got 3+2"
lc=8:lp=0        zz=0 zz=0  ours=1  "... got 8+0"
lc=0:lp=4        zz=0 zz=0  ours=0
lc=4:lp=4:eos=on zz=0 zz=0  ours=1
```

- **Cause.** `LzmaCoder::decode` (`src/pipeline/lzma.rs:55-72`) now goes through `decode_lzma1_streaming`. That calls `Engine::new` (`lazippier/src/decode/engine.rs:188`), which enforces the LZMA2-only `lc+lp <= 4` rule on every LZMA1 stream.
- **Source.** The routing change landed in round-10 (#143, c0786c2). Before it, LZMA1 went through `lazippy::decode::decode_7z`. I could not build the pre-#143 tree to run it, so "it used to work" rests on the diff, not a run.
- **Why the corpus missed it.** The pristine corpus only uses `lzma:lc=0:lp=2:pb=0` and the defaults, so it never reaches `lc+lp>4`. A random generator I added (`eos13.py`) hit it: 70 of 300 rows were this class. `lzma:eos=on` was not the trigger.
- **Contract hit.** This refusal is in the hard class (refuses what 7zz accepts), and it also breaks claim 4 (labels). An LZMA1 archive reports `(LZMA2:4) — LZMA2 chunk props`.

## Claims that survived

| # | Claim | Attack | Result |
|---|---|---|---|
| 1 | Pristine 130 refuses nothing | `pristine.py 130` (disproof binary) and `pristine12.py 130` (sevz binary at b46dcec, same seed), each vs 7zz 23.01 and 25.01, `x` and `t`, byte-compared | both `DONE 130 archives; bad rows 0` |
| 1b | `lzma:eos=on` and far-match finals | `eos13b.py 200`: LZMA1 `eos=on`, LZMA2 `c=64k`, `d=16`, 300 B to 1.1 MB, random data plus a far match (up to 273 B) at the very end | `DONE 200 bad 0` |
| 1c | Our own encoder's tails | `ownenc.py`: 120 `7zippy a` archives (lzma/lzma2, far-match tails) tested by ours and both 7zz | `DONE 120 bad 0` |
| 2 | Fork over-trigger on pristine | the 1b/1c rows above (direct-bit and pad-pull tails; the eos marker is covered by 1b) | none refused |
| 2b | Fork under-trigger and over-trigger on corrupted input | `fork.sh`: 15 XOR values (2, 4, 8, 16, 32, 64, 255, 170, 15, 240, 3, 7, 127, 254, 51) × last 14 packed bytes × (`fp_lzma1`, `fp_lzma2`, `s3n3`) × `x` and `t` × both 7zz | 45 grids per 7zz, all `0 divergent rows` |
| 3 | `tail.sh` grids (s1, s2, s3n3, a1, a4, a6, a7, s2a; XOR 85/1/128; last 512, stride 64 plus last 5) | both 7zz | 24 grids per 7zz, all 0 |
| 3b | `wide.sh` (s1, s3n3, a6, a4; last 512 at stride 3) | both 7zz | `DONE 171 offsets 0 divergent rows` for each of 3 archives on 23.01 and 25.01; a4 not counted separately |
| 3c | Stop-shape band: stride-1, last 512 B, XOR 85 and 1 | a6, s1, s3n3, a4, `fp_lzma1`, `fp_lzma2` on both 7zz | 12 grids per 7zz, each `DONE 512 offsets 0 divergent rows`. Round 12's 25 a6 rows are gone. |
| 5 | a6 104-family, b3 AES, b2 AES, b3_lzma1 | `grids.sh` via `sw4.py`: a6 (`r90` plus last 24), b3 with `-ppw`, b2 with `-ppw`, `b3_lzma1` (`r40`); 114/114/114/40 offsets, XOR 85 | 0 divergent rows on both 7zz |
| 4 | C4 `x -f IDX` | f1 idx4, g1 idx4 (`-pr7pw`), d1/d2 idx5, ours vs 23.01 vs 25.01 | target-member bytes equal on all (160241 / 19603 / 19978 / 19999). Ours rc=1 against 7zz rc=2; both nonzero, the known rc-number gap. |

## Wording and rc stability

- Last-60-byte flips on `fp_lzma1`, `fp_lzma2`, `s1`, `a6` (3 XORs each) always give rc=1.
- The refusals use two stable classes: `distance N exceeds available window (N)` and `LZMA backend error: corrupted LZMA stream: range coder stream-end state is not zero`. Neither carries an LZMA2 tag on the LZMA1 `eos` rows, so the round-12 label fix holds there.
- The LZMA1 label bug survives on the `Engine::new` props path (above).

## Not covered

- I did not re-run the 332-row battery or `cargo test`.
- I did not craft a stream with truncated-flush bytes from a foreign encoder.

**Verdict: BROKEN** (1 class: LZMA1 `lc+lp>4` refused with an LZMA2-labelled error). The fork-symbol refusal, the stop-shape rows, C4, the AES chains and the a6 family all held on both 7zz versions.
