# Round-11 re-break: extract-idx CRC ladder

**Verdict: BROKEN.** I changed nothing in the repo. My scratch files are in `/tmp/adv`.

- **F1 (worst class): false positives on pristine archives.** Pristine `7zz a -m0=lzma:eos=on` archives are refused by ours but accepted by 7zz.
- **F2: C1 stop-point residuals.** The delivered-prefix shape still diverges, so the claim "zero divergences" is refuted.

What held: the late-code rule produced no false negatives in my sweeps, the C4 `-f IDX` rows match 7zz, and the pristine fp repros open cleanly.

## F1 — pristine archives refused (BROKEN)

I generated 130 pristine archives with `7zz a`. They cover 13 method settings, solid and non-solid, over the `q0`–`q7` inputs. I ran both 7zz builds (23.01 and 25.01) and ours on each.

- **Result:** 20 rows were refused by ours, and 7zz returned rc=0 on both builds each time. The 20 rows are 10 archives times 2 modes (`x`, `t`).
- **Common cause:** every refused archive uses `lzma:eos=on`. The command `grep -vc eos=on` over the refused rows returned 0.
- **Archive count:** my script also builds `eos=on` archives for non-refused rows, so the refused-archive count is 10, not 130.

Minimal repro (`7zz a -y -m0=lzma:eos=on eos3.7z q3.bin`, 70000 B input):

```
7zz t eos3.7z                     -> rc=0   (23.01 and 25.01 both)
7zippy t eos3.7z                  -> "  Ok: q3.bin" then
  7zippy: coder error: LZMA2 backend error: corrupted LZMA stream: range coder stream-end state is not zero
  ours rc=1
7zippy x -o. eos3.7z              -> writes q3.bin (70000 B), rc=1
```

- **Same on `eosq0` (1-byte file) and `eos1` (5000 B).** The stream decodes fully and the CRC passes. The refusal comes from the post-decode end check.
- **Control:** `lzma:eos=off` gives rc=0 (`off3.7z`).
- **Not a stale-sibling artifact:** I rebuilt in `/tmp/adv/clean` at 195b233 with lazippier at e91cad1 and lazippy at 08f775f (#48). The binary differs from mine, but the result is the same, rc=1.
- **Regression, not pre-existing:** a build at 535fae2 (before round-10) with the same siblings gives `t eosq0.7z` and `t eos3.7z` rc=0, `Everything is Ok`.

Likely cause, which I didn't verify: the rule at `lazippier/src/decode/mod.rs:266` (`rc.residual() != 0`) probably doesn't account for the end-marker symbol. It is only a cause I'd check first, not something I traced.

The 60-archive set from round-10 does not include `eos=on`. That is why round-11 reported zero refusals.

**Non-EOS pristine rows:** zero refusals in the other 110 archives (the 130 minus the 20 refused rows).

Other pristine checks:

| Archive | 7zz 23.01 | 7zz 25.01 | ours |
|---|---|---|---|
| `fp_lzma1.7z` | 0 | 0 | 0, 3 files full |
| `fp_lzma2.7z` | 0 | 0 | 0, 3 files full |
| `r9/a6.7z` | 0 | 0 | 0 |
| `s2.7z` | 0 | 0 | 0 |
| `s1.7z` | 0 | 0 | 0 |
| `a1`, `a4`, `a7` | 0 | 0 | 0 |

**The fp_lzma2 tie claim ("q5 is really bad, both engines refuse") does not match the file.** `fp_lzma2.7z` is unchanged since 02:15 (md5 `b4cb2b34…`). Both 7zz builds extract all of `q3`, `q4` and `q5` (1500000 B) with rc=0, and so does ours. There is no refusal to tie on, and no stop bytes to compare. The round-10 report's 1143047-byte stop is not reproducible with this file.

## F2 — C1 stop-point residuals not closed (BROKEN, shape only)

I flipped bytes in the last 512 bytes of each packed stream. In every divergent row, ours writes more bytes of the last member than 7zz. In every row that diverges, both tools refuse (ours rc=1, 7zz rc=2).

Fixed grid, 8 archives, 13 offsets each (last 512 bytes at stride 64, plus the last 5 bytes at stride 1), at XOR 85, 1 and 128:

| Archive | XOR | Flip | Ours | 7zz (both versions) |
|---|---|---|---|---|
| a4 | 1 | 736307 | `p5` 5000 | 4997 |
| a6 | 85 | 646389 | `p5` 5000 | 4998 |
| a6 | 128 | 646261 | `p5` 4943 | 4929 |

The other 21 archive × XOR cells had no divergence.

Wide grid, XOR 85, stride 3 over the last 512 bytes, 171 offsets per archive:

| Archive | Divergent rows | Examples (flip: ours vs 7zz) |
|---|---|---|
| s1 | 4 | 29574 (19928 vs 19922), 29733 (19983 vs 19973), 29754 (19985 vs 19975), 29787 (20000 vs 19996) |
| s3n3 | 2 | 29695 (19968 vs 19961), 29770 (19992 vs 19991) |
| a6 | 11 | 646150 through 646387, differences up to 11 bytes |
| a4 | 2 | 736286 (4999 vs 4990), 736358 (4976 vs 4975) |

- 29695 on s3n3 is the same row round-9 and round-10 reported.
- 29733 and 29754 sit inside the 29696–29752 range the round-11 claim says is swept to zero.
- I re-ran s1 flip 29574 by hand against both 7zz builds. Ours gives 19928 B and rc=1. 7zz 23.01 and 25.01 both give 19922 B and rc=2.
- Totals: 19 divergent rows over 684 wide-grid offsets, plus the 3 fixed-grid rows, so 22 in all.

## What survived

- **Late-code false negatives:** none found. Across the fixed and wide grids, plus the 4 earlier `sw4.py` s1/s3n3 style rows, there was no row where ours returned rc=0 and 7zz refused, or the reverse. Every divergence was a shape row, not an rc row.
- **C4 `x -f IDX` failing writes the delivered prefix.** I checked ours against 7zz 23.01 and 25.01.

| Archive | Index | Ours | 7zz (both) |
|---|---|---|---|
| `f1.7z` | 4 | `b4.bin` 160241, rc=1 | 160241, rc=2 |
| `g1.7z` (`-pr7pw`) | 4 | `f2.bin` 19603, rc=1 | 19603, rc=2 |
| `d1.7z` | 5 | `m5.bin` 19978, rc=1 | 19978, rc=2 |
| `d2.7z` | 5 | `m5.bin` 19999, rc=1 | 19999, rc=2 |

- **Rustdoc:** `cargo doc --no-deps --lib` finishes with no warnings.

## Not run

- The b2/b3 AES chains.
- The a6 104-offset family.
- The round-9 multi-member shapes against the predicate.

I stopped at the false positive. I also didn't re-run the 332-row battery or `r9_b2_flat_vs_streamed_agree`.

## Notes

- **`lazippy` checkout is dirty.** `/home/termag/termag/projects/lazippy` is on branch `decode-strict-tail` with an uncommitted `decoder.rs` diff. The diff adds `derive(Clone, Copy)` and `reset_over_read`, which `lazippier/src/decode/rc.rs:566` calls. That matches merged #48 (08f775f), so I rebuilt clean to rule it out.
- **Misleading error text.** An LZMA1 `eos=on` stream reports `LZMA2 backend error: corrupted LZMA stream…`. It comes from the lazippier engine, so the label is wrong for LZMA1.

## Ledger

| Claim | Command | Result |
|---|---|---|
| No pristine archive refuses | `pristine.py 130`, both 7zz builds | **refuted:** 20 rows, all `lzma:eos=on` |
| Not a stale-sibling artifact | clean rebuild at 195b233 + e91cad1 + 08f775f (`t eos3.7z`) | survived (still refused) |
| Regression, not old | 535fae2 build, `t eosq0.7z eos3.7z` | rc=0, so new since round-10 |
| fp repros open | `7zippy t` on the fp repros and a6/s2/s1/a1/a4/a7 | survived |
| fp_lzma2 q5 stream-end state is really bad | `7zz x` on both versions | not reproducible, 7zz delivers all 1500000 B |
| C1 residuals zero | `sw4.py` on 8 archives, last 512 bytes | **refuted:** 22 shape rows |
| Late-code false negatives | same sweeps | none |
| C4 shapes | `x -f IDX` against `7zz x … name` | survived on 4 rows |
| Rustdoc | `cargo doc --no-deps --lib` | no warnings |

**Verdict: BROKEN.**
- **F1:** pristine `lzma:eos=on` false positives, a regression since 535fae2.
- **F2:** C1 stop-point shape residuals on s1, s3n3, a4 and a6.
