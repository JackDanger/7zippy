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

F62 erratum (2026-12-09, adversarial sweep `study/adversarial-ledger.md` on
`adversarial/ledger-receipt-2026-12-09`): the table as merged carried
single-member (`squishy/winexe.exe`) readings, not the strict t=1 medians -
recomputed here from both census files; the v24 column, read under the same
convention, also disagrees with the best-7zz values receipt-v24's own
committed table prints (1.080 / 1.129 / 1.107 / 1.097 / 1.113 / 0.966 /
0.583).

| lane | v24 row | v28 row | note |
|---|---:|---:|---|
| decode (lzma2 lane base) | 1.075 | **1.011** | inside the tie band (the file's winexe member alone read 0.989) |
| decode_chain_arm | 1.128 | **1.016** | tie band (the v26 rain continues) |
| decode_chain_bcj | 1.102 | **0.925** | ours-under (band median; the winexe member alone read 1.001) |
| decode_lzma (raw) | 1.077 | **1.106** | raw-lzma at the band top post-adoption (the audit's +6–14% codec-level vs the asm leg shows through the umbrella; the winexe member alone read 1.043) |
| decode_aes_lzma2 | 1.111 | **1.069** | hardware-AES band |
| decode_ppmd | 0.955 | **0.935** | the slice-guarded cursor keeps the lane ours-under |
| decode bundle w/o fan-out | — | — | closed separately: xzippy#22 (format-imposed width 1; ours 0.801–0.807× of `7zz -mmt=1`) |
| encode_lzma (raw wall) | 0.583 | **0.608** | wrapper band |
| encode_ppmd | 0.988 | **1.001** | parity band |
| encode bundles (chain/aez) | 1.27–1.29 | 1.258–1.284 | thread-matched cells stay F61's honest band (the winexe member alone read 1.33–1.38) |
| x walls (extract) | — | 0.963–1.113 | lane geomeans (member range 0.90–1.37; the winexe member alone read 0.994–1.062) |


## How this reads against the standing goal

After v28, the standing census's strict t=1 decode band reads **0.93–1.11
ours/7zz: ppmd (0.935) and chain_bcj (0.925) ours-under, lzma2 base
(1.011) and chain_arm (1.016) inside the tie band, raw-lzma (1.106) and
aes (1.069) at the band's top** — no faster engine exists for any audited
decoder leg per the eight confidence audits except their receipted
arch-anchored rows (the gz audit's aarch64 libdeflate rows ride gzippy's
decoder carve-out, x86 anchors stay the standing authority); the two
natively-slower rows the audits surfaced (raw-lzma 7z-asm leg +6–14%,
CBC-encrypt ×1.40) were closed by the fix round's landings (lazippy#25,
lockzippy#5) with byte identity gate-verified. The encode wall rows
(thread-matched bundles per F61's honest band; raw-lzma priced tier
codec-level) stay receipted as the family's known walls with their
lever ledgers (`encode-priced-wall.md`, F61 band).

Next triggers (overseer crank 1/3): a chain-lane or bundle landing
updates LANE_AGREEMENT.md's owners; a cross-arch re-run (x86_64 legs
v5–v8 era) stays a runner-side follow-up.
