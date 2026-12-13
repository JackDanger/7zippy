# Eleventh pass: BROKEN, one class (H2's unknown-method-ID half)

**Head tested:** 8e3ed27, rebuilt locally (`cargo build --release`, 17:57). 7zz 23.01 and 25.01 arm64 were both run on every row. I changed nothing in the repo; all scratch work is in `/tmp/e15`.

## BROKEN: unknown method-ID forges still refuse with the old mislabel

The claim was that props ≥225 and unknown method-ID forges refuse with the Unsupported Method class. The props ≥225 half holds. The unknown-ID half does not.

Repro on the round-14 fixture (also the shape the round-15 commit message describes):

```
$ 7zippy t /tmp/r14/unkid.7z; echo rc=$?
  CRC FAILED: f.bin
1 of 1 file(s) failed CRC verification.
7zippy: CRC failed: file 0 (streamed decode of folder 0): header afedc87a, written 00000000
$ 7zz t /tmp/r14/unkid.7z | grep -iE 'error|unsupp'
ERROR: Unsupported Method : f.bin
```

Both 7zz builds (23.01 and 25.01) print `Unsupported Method` on every unknown-ID forge below. Ours prints CRC-FAILED plus `written 00000000` on all of them, in both `x` and `t`. The rc is nonzero everywhere, so this is a wording bug, not an rc bug. Each shape below was run through `x` and `t` against 23.01, 25.01 and ours:

| Forge (ID bytes replacing `23 03 01 01 05`) | 23.01 | 25.01 | ours |
|---|---|---|---|
| `03 7f 7f` with props | UNSUP | UNSUP | CRC,HDR |
| `03 04 f7` with props | UNSUP | UNSUP | CRC,HDR |
| `03 04 01` with props | UNSUP | UNSUP | CRC,HDR |
| 1-byte ID `ae`, with props | UNSUP | UNSUP | CRC,HDR |
| 1-byte ID `ae`, no props | UNSUP | UNSUP | CRC,HDR |
| 2-byte ID `7f7f`, no props | UNSUP | UNSUP | CRC,HDR |
| 3-byte ID `7f7f7f`, no props | UNSUP | UNSUP | CRC,HDR |
| 4-byte ID `06f10709`, with props | UNSUP | UNSUP | CRC,HDR |
| near-miss `030109`, with props | UNSUP | UNSUP | CRC,HDR |

The compound sweep (`/tmp/e15/comp.py`) ran 960 cases and 640 diverged. Every diverging row is an unknown-ID forge, and the 320 `CRC,HDR` rows hit both `x` and `t`. Counts per shape: ID `037f7f` with props <225 and with props ≥225, ID `0304f7` likewise, each 40 per mode per base archive.

**Likely cause.** I read only the source locations, not a debugger trace. `dispatch.rs:186` does raise `unsupported_method`. The `t` handler in `src/cli.rs:~1299` only converts when the error is `SevenZippyError::UnsupportedMethod`. The streamed route (`read.rs:2078`, "streamed decode of folder N") never reaches that arm for an unknown ID. It reports an empty output with a CRC mismatch instead.

**Test gap.** The only round-15 H2 fixture is `r15_props225.7z`. There is no unknown-ID fixture, which is why the battery stayed green. STATUS.md line 32 says "props ≥ 225 / unknown-method-ID refusals raise … Unsupported Method". That is half true.

## What survived

- **H1, forged-dict space: closed.** My own generator (`/tmp/e15/gen.py`) built these inputs:
  - 13 payloads: short-distance, 300 KB of zeros, and long-distance repeats at exact distances 100, 4094, 4095, 4096, 4097, 4098, 8192, 65535, 65536, 65537 and 300000, plus a mix.
  - eos on/off, solid on/off, and the header unencoded so the props are patchable.
  - 49 dict byte-patterns: little-endian and big-endian values, 1, 2, 3, 100, 255, 256, 4094, 4095, 4096, 4097, 8191, 8192, 65535, 65536, `0x00ff`, `0xff00`, `0x00ff00`, `0xff0000`, `0x0100ff`, 2^24, `0xffffff`, `0x7fffffff`, `0x80000000`, `0xffffffff`, and raw patterns like `00100000` and `ff0f0000`.
  - Patched into all folders or the first folder only, with header CRCs recomputed, run through `x` and `t`.

  Result: `rows 8232 diverging 0`. It checked rc, extracted file set and sizes, and the refusal wording class against both 7zz builds.
- **The clamp threshold is identical across 23.01, 25.01 and ours** (`/tmp/e15/thr.py`, `bad 0`, so there is no dominant-build question). The rule is that a match of distance D decodes if and only if D ≤ max(dict field, 4096). Minimum accepted field per distance:

  | Distance D | Min accepted field (all three) |
  |---|---|
  | 4094, 4095, 4096 | 1 |
  | 4097 | 4097 |
  | 4098 | 4098 |
  | 8192 | 8192 |
  | 65536 | 65536 |
  | 65537 | 65537 |

  Fields scanned per distance: 1, 2, 4095, 4096, 4097, D-2, D-1, D, D+1, D+2 and 2D.
- **H2 props ≥225 on a valid LZMA1 ID: closed.** On both bases and every dict value (0, 1, 100, 4095, 4096, 65535, `0x00ff`, `0xff00`, `0x7fffffff`, `0xffffffff`), props 225, 226, 254, 255 and `0xe0` gave UNSUP / UNSUP / UNSUP (23.01 / 25.01 / ours) in both `x` and `t`, with no CRC tail. Props <225 with a tiny dict gave DATA on all three or clean accepts, never UNSUP. Compound props-forged × dict-forged on a valid ID is therefore parity.
- **Standing grids replayed on the merged head, 0 divergent rows each:**
  - `wide.sh` on a6 (spec `646069:646581:3`): `DONE 171 offsets 0 divergent rows`
  - `grids.sh` AES lane b3 pw (`r90,735000:735024:1`): `DONE 114 offsets 0 divergent rows`
  - `tail.sh` on s1, xor 85 and xor 1: `DONE 13 offsets 0 divergent rows` for each

  These ran against 23.01 only, via `sw4.py` on PATH. I did not re-run them against 25.01, and I did not run the full round-14 `sweep.py` or `patch.py` batteries. My coverage is the targeted dict, props and ID sweeps above plus these three grids.

## Noted, outside the H1/H2 claim

On mid-stream data errors such as a window breach or a flipped byte, `t` on ours prints `CRC FAILED: f.bin` and a `1 of 1 file(s) failed CRC verification.` line before the coder error. 7zz prints only `ERROR: Data Error : f.bin`. A single flipped byte at offset 100 of `b_lzma.7z` reproduces it; the output is shown above under `/tmp/e15/flip.7z`. rc parity holds, and I treated this as a standing convention and masked CRC when DATA was also present. Unless there is a documented waiver for it, it is the same family as the H2 mislabel.

## Verdict: BROKEN

H1 is closed. H2 is closed for props ≥225 but open for unknown method IDs. The fix is to route the streamed-folder unknown-coder case through the `UnsupportedMethod` error (or detect it in the `t` handler), and to add an unknown-ID fixture and battery row. Re-run `/tmp/e15/comp.py`; it should end at `bad 0`.
