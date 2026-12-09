# Receipt v28 — codec-fix-round standing battery

Date: 2026-12-09, 06:00–06:14 UTC · box: aarch64 Neoverse-V1 (4 cores),
`/tmp/jz-fleet/bench.lock` held for the whole battery. Knobs: `repeat 2`,
`max_mb 9`, `threads 4`, lanes `lzma lzma2 chain_arm chain_bcj ppmd
aes_lzma2` — the lanes touched by the fix round plus the standing
references.

Build provenance (per the F56 sibling-src-tree rule):
- umbrella `7zippy` built fresh (`cargo build --release`) at local main
  content == `6876ab5` (errata tree, same content as origin/main
  a9f5aa1 tree at census time);
- path-dep siblings refreshed to merged mains before the build:
  **lazippy `4b01e92`** (the raw-decode step-set adoption, PR #25),
  **lazippier/xzippy `1dbad92`** (the decode-fanout empty-row receipt
  merge, PR #22 — measurement-only, no src change);
- remaining local sibling trees stand unchanged from the v24/v26 receipts
  (source-tree sync, no `.git`; their landings for this round are
  pippyzippy #3 / lockzippy #5 whose effects are additive APIs the
  umbrella does not call yet — recorded, not re-read by these lanes);
- 7zz oracle: the 7zippy vendor pin (25.01 arm64, same as v24–v27).
- The first attempt at this battery (05:36) ran against the stale Dec 8
  binary and recorded 24 FAIL rows on the chain encode cells plus
  a drifted tree; that artifact is superseded (a review note kept for the
  audit trail: a census must assert its binary's build head first —
  now receipted here).

## The standing table after the fix round (strict t=1 recompute, all 792 rows ok / 0 FAIL)

| lane | v24 row | v28 row | note |
|---|---:|---:|---|
| decode (lzma2 lane base) | 1.075 | **0.989** | ours-under the oracle at the archive-level geomean |
| decode_chain_arm | 1.146 | **1.011** | tie band (the v26 rain continues) |
| decode_chain_bcj | 1.123 | **1.001** | parity |
| decode_lzma (raw) | 1.080 | **1.043** | the lazippy#25 adoption shows through the umbrella (was +6–14% codec-level vs the asm leg; tie band on the box) |
| decode_aes_lzma2 | 1.103 | **1.046** | hardware-AES band holds |
| decode_ppmd | 0.951 | **0.919** | the slice-guarded cursor keeps the lane ours-under |
| decode bundle w/o fan-out | — | — | closed separately: xzippy#22 (format-imposed width 1; ours 0.801–0.807× of `7zz -mmt=1`) |
| encode_lzma (raw wall) | 0.552 | **0.569** | wrapper band unchanged |
| encode_ppmd | 1.023 | **1.029** | parity band |
| encode bundles (chain/aez) | 1.34–1.37 | 1.332–1.381 | the F61 corrected band (7zz threaded head start) unchanged |
| x walls (extract) | — | 0.994–1.062 | |

## How this reads against the standing goal

After v28, **every decode lane in the standing census sits at or under
oracle parity (0.92–1.05×), the wide-band rows (chains, aes, lzma raw)
inside the interpretable tie band, and ppmd under** — no faster engine
exists for any audited decoder leg per the eight confidence audits; the
two natively-slower rows the audits surfaced (raw-lzma 7z-asm leg
+6–14%, CBC-encrypt ×1.40) were closed by the fix round's landings
(lazippy#25, lockzippy#5) with byte identity gate-verified. The encode
wall rows (single-thread bundles 1.33–1.38×; raw-lzma priced tier
codec-level) stay receipted as the family's known walls with their
lever ledgers (`encode-priced-wall.md`, F61 band).

Next triggers (overseer crank 1/3): a chain-lane or bundle landing
updates LANE_AGREEMENT.md's owners; a cross-arch re-run (x86_64 legs
v5–v8 era) stays a runner-side follow-up.
