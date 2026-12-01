# Compile-profile tier receipt (`perf/profile-tier`, 2026-12-01)

Question: can `lto` / `codegen-units` tuning close any part of the ~10%
native-vs-wrapper decode gap (lazippy native ~105 MiB/s vs lzma-rust2 wrapper
~117 MiB/s)? Finding: **the tier is already maxed and is not load-bearing** —
`[profile.release]` has run `lto = "fat"`, `codegen-units = 1`, `opt-level =
3`, `strip = true` through every existing receipt, and rolling back to thin
LTO — or to NO LTO at all — moves the bundled decode row by ≤ +0.9%.

## Method

Clone `/tmp/h2-profile-tier` @ f51af87, branch `perf/profile-tier`; variants
differ ONLY in `[profile.release]`. Baseline control = same-tree binary built
at the as-is profile, standing in every interleaved run. Bundle decode:
`taskset -c 0-3 7zippy t multi.us.7z` (census v11 `fanout/8files` bundle,
12.44 MB archive / 28.79 MB out), 5 runs order-alternating, medians. Encode:
`7zippy a -mlzma2:1m` the 8 members, 5 runs. Single-file: `t` on `u.7z`
(1.14 MB). Identity: `x` root-diff across variants, `Ok:` counts, sha256 of
re-encoded archives.

Noise floor (identical binary vs itself, same protocol): decode medians
611.0 vs 611.2 ms (−0.0%), single −0.3%, encode −1.6%. Session drift hit
encode walls only (3369 → 3940 ms across sessions; interleaved A/B in one
session absorbs it); decode stayed flat 605–613 ms all session.

## Numbers

| variant | [profile.release] | clean build | binary | bundle decode (vs control) | single t | bundle encode |
|---|---|---|---|---|---|---|
| base (as-is; task's variant B) | lto="fat", cg=1 | 27.7 s | 988,272 B | control 609.9–611.7 ms | 70.4–70.7 ms | control |
| A: thin | lto="thin", cg=1 | **22.3 s (−19%)** | 1,053,808 B (+6.6%) | 604.4 ms (**+0.9%**) | 70.0 ms (+1.0%) | 3899 ms (+1.1%) |
| C: no LTO | lto=false, cg=1 | 24.8 s | 1,119,448 B (+13.3%) | 607.1 ms (**+0.7%**) | 70.4 ms (+0.1%) | 3942 ms (−0.3%) |
| base2 repro | identical to base | 28.7 s | 988,272 B | 609.9 ms (+0.3%) | — | — |

Anchors: base decode 611.0 ms vs census-v11 receipt 615.8 ms (−0.8%); 7zz
control 150.4 ms vs receipt 156.0 ms; bundled `t` ratio 4.06× vs 7zz (plain
`t`, pre parallel-extract fix). Identical-binary deltas ≈ noise floor.

Bit-exactness: re-encode sha256 `a31e48f1b2f6798b…b74c` identical across all
three profiles **and equal to the census v11 bundle archive**; `x` of the
bundle diff-clean across profiles (extract-tree digest `5ecbc14da4670120`);
`Ok:` 8/8 every profile. Integer math, outputs untouched, as predicted.

## Decision ladder

No variant reaches ≥ +5% (max +0.9% vs a ±0.4% noise floor; all within
±1.1%). Ladder answer: **record, do not land** the profile change. The
landing-relevant residue:

- `lto = "fat"` costs +19% clean-build wall vs `thin` for zero measured
  decode/encode/ratio difference on census shapes (thin binary is +6.6% —
  fat stays size-optimal). If build turnaround ever matters more than binary
  size, thin is a free swap; it is NOT a decode lever.
- The ~10% wrapper gap is not an LTO artifact: even `lto = false` matches fat
  decode here, so cross-crate inlining across the lazippy boundary is not the
  missing piece; the STATUS "body-level codegen" candidates (gated asm on the
  probability-bit lane, 1536-vs-2048 B literal rows, PGO) remain the only
  named tier left, with PGO the last profile-adjacent one.
