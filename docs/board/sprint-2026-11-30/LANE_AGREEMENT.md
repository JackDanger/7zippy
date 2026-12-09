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
| lzma decode (raw, dict 8 MiB) | **ours-under post-correction (lazippy#26 med-of-4: 3-shape geomean 0.981; the first receipt had read its throughput column as a time ratio — inverted)** | decode lzma 1.077 (v24) → 1.106 re-read at v28 (F62 erratum) | ⚠️ census-vs-grid envelope | the codec-level grid at dict 8 MiB now reads ours-under 0.981, while the archive census cell (dict 1 MiB, container path) reads 1.106 — an envelope difference (dict size + archive-level access pattern), not a sign contradiction; ⚠️ until the next census re-read pins whether the adoption carries at dict 1 MiB | lazippy / 7zippy |
| lzma2 decode (streams) | ours/asm tie 0.97–1.03 (xzippy, census-envelope streams) | 1.075 (v24) → 1.00 (v26 crossover) | ✅ | the 23% pre-v26 disagreement collapsed with xzippy#19 (pointer cursors + walks) — keep tied at each landing | xzippy / 7zippy |
| bcj / chain lanes | all 144 jumpzippy grid rows ours-under ("jz") | bcj_x86 1.071 (v24) → x wall 0.971 (v26); chains 1.102–1.156 → ≤1.016 | ✅ | end-to-end chain ownership → crank 1; re-verify at each landing | jumpzippy / 7zippy |
| bzip2 decode | bundle census 0.83–0.88× ours-under (bzippy2 audit + overhead note) | 0.863 strict-t1 (v24); v20c-v25b 0.86–0.88 (F62 erratum: the merged cell read 0.884 — a single-member value) | ✅ | F60 — the receipt TABLES said 1.17–1.21; the files always said ours-under. Table/text now corrected (STATUS.md errata) | bzippy2 / 7zippy |
| ppmd decode | audit: real members at/under C; pure-run +9–13% vs C / +17–20% vs turbo | ENCODE 0.992 / DECODE 0.976 (v27 cell) | ✅ post-fix | zeros/seq rows FLIPPED ours-under by the slice-guarded cursor (pippyzippy#3: turbo 0.546–0.974, c 0.767–0.957); real members inside the audit wobble band | pippyzippy / 7zippy |
| ppmd encode | post-landing flagged cells ≈1.00 codec-level; pure-run banked residual stays | ENCODE 0.992× (v27 census cell) | ✅ reconciled | the audit's +2.4% A0 row was a co-tenanted window (its own ±20–45% swings); focused cells ≈1.00 and the census cell agrees in-band — the opposite-sign flag is resolved (pure-run rows are a shape-class residual, receipted) | pippyzippy / 7zippy |
| deflate / deflate64 | (no sibling audit this round; gzippy x86 anchors are the standing authority) | 0.626 / 0.713 | ✅ | gz's aarch64 row is a hand-to-owner finding; do not read it against the census cell | gzippy / 7zippy |
| delta filter | all rows ours-under ≥2.6× (dz audit) | 1.148 (v24; rider = the LZMA2 band; F62 erratum — the merged cell read 1.134, a single-member value) | ✅ | filter is far under; the lane's load is the range coder | deltazippy / 7zippy |
| aes_lzma2 | KDF + CBC-decrypt ours-under; CBC-encrypt now tie-within-noise (lockzippy#5: residual ≈0.3 ns/block ≈ 1 cycle, serial-chain ceiling reached in pure Rust) | 1.111–1.144 (v24) | ✅ | CBC-encrypt flips from the ×1.40 NO-GO to the 1.406–1.415 GB/s band with 7zz/OpenSSL; the successor to the RustCrypto upstream-contribution note is landed in-tree (`HotCbc256`) | aeszippy (the lockzippy→aeszippy rename completed upstream 2026-12-09) / 7zippy |
| bundle decode fan-out (threadscal) | **RE-OPENED (2026-12-09, adversarial-bundle)**: xzippy#22's width-1 finding holds for single-file census streams; on the `-mmt=4`-written bundle 7zz's Lzma2DecMt DOES scale its own decode t1→t4 (1.46–1.73× across two windows), and 7zippy knob-off read 1.48–1.53× behind 7zz on 7zz's own solid-block bundle at t=4 — the residual is substantially decode-schedule (ours left intra-folder dict-reset width unused), not write shape; closed as schedule-fixed by `7ZIPPY_BLOCK_DECODE=1` (see the study) with the census-pair note standing | decode t=4 knob-ON pairs read 1.01–1.06 (7zz's own bundle) / census pair 1.04–1.18 (was 1.23 v24 / 1.64 v21) | ✅ post-fix | `7ZIPPY_BLOCK_DECODE=1` byte-identically cuts single-coder LZMA2 folders at dict-reset chunks into the flat block pool; the write-side `XZIPPY_PAR_CHUNK` knob stays the archive-shape lever; Lzma2DecMt read-ahead carries the small remainder | xzippy / 7zippy |
| encode bundle (threadscal) | (not in a sibling audit — umbrella-owned) | t1 1.21 / t2 1.53 / t3 1.10 / t4 1.47 (chain t4 1.73–1.77) | ⚠️ | F61 — standing text quoted only the t=1 cell; corrected in STATUS.md; the 7zz threaded head start stands | 7zippy / xzippy |
| raw-LZMA encode (priced tier) | 1.20–2.60× codec-level (lazippy audit) | 0.583 (raw wall, census) | ⚠️ | census cell rides the wrapper (+threading); the priced tier's parser wall is codec-level — envelope already receipted (`encode-priced-wall.md`), re-census after any parser-fusion landing | lazippy / 7zippy |
| AES KDF amortization (multi-folder archives) | receipts timed ONE folder (model-cycle at C parity) | **NEW-GAP** (7z#102 Claude audit): derive_key re-ran per folder; a 2000-folder archive read 6.36 s vs 7zz's 0.70 s | ✅ **LANDED** (perf/claude-audit-fixes): memoized derive_key per (password, salt, cycles) + in-place decrypt in the bond-graph stage; 2000-folder rows take the fix's own receipt | 7zippy |
| AES encode route | lockzippy#5 landed HotCbc256 additively | **STALE-ROUTE** (7z#102): the umbrella's encrypt_7z still rode the 0.96 GB/s allocating path | ✅ **LANDED**: AES encode = cached KDF + zero-pad + `encrypt_aes256_cbc_in_place_hot`; ciphertext bit-identical per (key, iv), IV still per-folder entropy | 7zippy |
| Copy coder zero-copy | no census lane covers `-m0=copy` | **NEW-GAP** (7z#102): decode re-copied the whole packed stream (256 MB member → 526 MB RSS, ~4x wall) | ✅ **LANDED**: `decode_owned` returns the owned buffer | 7zippy |
| Memory axis (t/x RSS) | receipts covered walls, never resident memory | **NEW-GAP** (7z#102): 64 MB member reads at 89.6 MB RSS vs 7zz's 6.1 MB (knob-on worse) | ⚠️ OPEN — the right-sized fix is the streaming extract route (the #13-named follow-up); receipted, not hidden | 7zippy |
| gzippy C objects in its default build | "production graph pure-Rust end-to-end" | nuance (7z#102 purity.md): `libz-ng.a`/`libdeflate.a`/`librpmalloc.a` COMPILE in the default build via flate2/gzippy deps; zero foreign symbols link into the aarch64 binary | ⚠️ OPEN (owner call): gate the C objects out of gzippy's default manifest; link-level purity stands | gzippy |

Next update triggers: any sibling confidence-grid landing, any census receipt
≥v28, any chain-lane or bundle-fan-out landing (crank 1/2).
