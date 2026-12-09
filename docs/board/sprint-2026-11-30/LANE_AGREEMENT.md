# LANE_AGREEMENT.md — the rolling lane × (harness, census, Δ) table

Overseer crank 5 (CONFIDENCE_ROUND_OVERSEER.md §3.5): a lane may not stand
in two receipts with opposite signs. This table is the owner's standing
reconciliation — the owner of each landing updates its row at merge time.

Legend: **harness** = the sibling's FFI-anchor grid receipt (matched
settings, one box window); **census** = the umbrella's per-lane geomean
from `data/census-v*.jsonl` (strict thread-1 pairing per (corpus, level));
**Δ** = census/harness — a lane with |Δ| > 20% or an opposite sign needs an
envelope note before the next standing-rule round.

Owner = the sibling whose repo owns the lane's coder + the umbrella lane
member (7zippy `src/pipeline/`).

| lane | harness (confidence audit, 2026-12-08) | census (v24–v27 raw) | Δ | envelope note | owner |
|---|---|---|---|---|---|
| lzma decode (raw, dict 8 MiB) | +6–14% vs 7-Zip 25.01 asm leg (all shapes) | decode lzma 1.077–1.082 | ✅ agree | dict 1 MiB (census cell) vs 8 MiB (audit): same direction, audit margin wider at the bigger dict | lazippy / 7zippy |
| lzma2 decode (streams) | ours/asm tie 0.97–1.03 (xzippy, census-envelope streams) | 1.075 (v24) → 1.00 (v26 crossover) | ✅ | the 23% pre-v26 disagreement collapsed with xzippy#19 (pointer cursors + walks) — keep tied at each landing | xzippy / 7zippy |
| bcj / chain lanes | all 144 jumpzippy grid rows ours-under ("jz") | bcj_x86 1.071 (v24) → x wall 0.971 (v26); chains 1.102–1.156 → ≤1.016 | ✅ | end-to-end chain ownership → crank 1; re-verify at each landing | jumpzippy / 7zippy |
| bzip2 decode | bundle census 0.83–0.88× ours-under (bzippy2 audit + overhead note) | 0.884 strict-t1 (v24); v20c-v25b 0.86–0.88 | ✅ | F60 — the receipt TABLES said 1.17–1.21; the files always said ours-under. Table/text now corrected (STATUS.md errata) | bzippy2 / 7zippy |
| ppmd encode | +2.4% vs the 26.06 C codec-level (real members; +45–50% pure runs) | ENCODE 0.992× (v27 census cell) | ⚠️ | **opposite sign**: codec-level 1-thread vs archive-level threaded cell; envelope un-reconciled (thread budget / level ladder / container overhead) — needs the envelope note at the next landing | pippyzippy / 7zippy |
| deflate / deflate64 | (no sibling audit this round; gzippy x86 anchors are the standing authority) | 0.626 / 0.713 | ✅ | gz's aarch64 row is a hand-to-owner finding; do not read it against the census cell | gzippy / 7zippy |
| delta filter | all rows ours-under ≥2.6× (dz audit) | 1.134 (v24; rider = the LZMA2 band) | ✅ | filter is far under; the lane's load is the range coder | deltazippy / 7zippy |
| aes_lzma2 | KDF + CBC-decrypt ours-under (lockzippy audit); CBC-encrypt ×1.40 NO-GO | 1.111–1.144 (v24) | ✅ | the software-SHA residual is fixed upstream in the sibling; the census row's band follows the same levers | lockzippy (aeszippy pending rename PR#2) / 7zippy |
| bundle decode fan-out (threadscal) | (not in a sibling audit — umbrella-owned) | decode t=4: 1.23 (v24) / 1.64 (v21) | ⚠️ | crank 2: folder-parallel vs 7zz container-chunked single-folder is still unmeasured; needs the umbrella prototype slice | 7zippy + lazippy |
| encode bundle (threadscal) | (not in a sibling audit — umbrella-owned) | t1 1.21 / t2 1.53 / t3 1.10 / t4 1.47 (chain t4 1.73–1.77) | ⚠️ | F61 — standing text quoted only the t=1 cell; corrected in STATUS.md; the 7zz threaded head start stands | 7zippy / xzippy |
| raw-LZMA encode (priced tier) | 1.20–2.60× codec-level (lazippy audit) | 0.583 (raw wall, census) | ⚠️ | census cell rides the wrapper (+threading); the priced tier's parser wall is codec-level — envelope already receipted (`encode-priced-wall.md`), re-census after any parser-fusion landing | lazippy / 7zippy |

Next update triggers: any sibling confidence-grid landing, any census receipt
≥v28, any chain-lane or bundle-fan-out landing (crank 1/2).
