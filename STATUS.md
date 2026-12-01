# 7zippy STATUS

**Current focus:** Census receipts v6–v9 (aarch64 median-of-N + x86_64 + macOS-arm64 runner rows, same-commit three-arch anchor; thread-scaling fan-out cell landed, runner receipts pending the bundle-fix rerun) are the instrument. The cheap structural decode-lever family is closed with receipts (literal-loop −4.7%, dict/out bulk +0.45%, rc byte source +0.60%, call boundaries −2.25%); the ~10% wrapper gap points at body-level codegen detail — remaining candidates: differential-gated asm on the probability-bit lane, the 1536-vs-2048 B literal-row codegen question, PGO/LTO. **Encode census-flip is measured closed: no depth satisfies both bands** (mixed output depth-flat 0.9993× vs wrapper; real-text bands clear only at d≈512 where the wall is 24–34×) — census encode keeps the wrapper route, depth-sweep instrument landed (lazippy PR #12); the remaining encode unlock is the per-position match-finder shape (candidate-list-changing family). Thread axis: CLI fan-out live; chunk-parallel decode stays a tracked Phase-2 item.

**Phase 1 exit criterion** (user-set, 2026-05-13): every codec row reaches **Decode=✅, Encode=✅, Oracle=✅**. Streaming, Bench, and Fuzz columns are not part of the Phase 1 gate.

| Coder | Crate | Decode | Encode | Streaming | Oracle | Bench | Fuzz |
|---|---|---|---|---|---|---|---|
| Container header | 7zippy | ✅ | ✅ | n/a | ✅ | ✅ | ⬜ |
| EncodedHeader (0x17) | 7zippy (in-tree) | ✅ | n/a | n/a | ✅ | ⬜ | ⬜ |
| Copy | 7zippy (in-tree) | ✅ | ✅ | ✅ | ✅ | ✅ | ⬜ |
| LZMA | lazippy (native decode) | ✅ | ✅ (wrapper) | ⬜ | ✅ | 🟡 | ⬜ |
| LZMA2 | xzippy (native chunk walk over lazippy) | ✅ | ✅ | ⬜ | ✅ | 🟡 | ⬜ |
| PPMd | pippyzippy | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BZip2 | bzippy2 | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| Deflate | gzippy 0.8 | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| Deflate64 | gzippy 0.8 | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BCJ (x86) | jumpzippy | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BCJ (ARM) | jumpzippy | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BCJ (ARM-Thumb) | jumpzippy | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BCJ (PPC) | jumpzippy | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BCJ (IA64) | jumpzippy | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BCJ (SPARC) | jumpzippy | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| BCJ2 | jumpzippier 0.0.2 | ✅ | ✅ | ⬜ | ✅ | ⬜ | ⬜ |
| Delta | deltazippy | ✅ | ✅ | ✅ | ✅ | ⬜ | ⬜ |
| AES + SHA-256 | lockzippy 0.0.2 | ✅ | ✅ | n/a | ✅ | ⬜ | ⬜ |

**Symbols**: ⬜ not started, 🟡 in progress, ✅ done, ❌ blocked

**Supporting machinery**:
- `make status` → runs `scripts/status.sh` which extracts the "Current focus" line and the next ⬜ row.
- Pre-commit hook warns if a PR touches `src/` but not `STATUS.md`.
- Each sibling crate ships its own internal `STATUS.md` for piece-level state (range coder, literal decoder, etc.) — the umbrella table is codec-level only so it stays scannable.
- Upstream sibling renames 2026-05-18: lazippier→xzippy, jumpzippier→bcjzippy, lockzippy→aeszippy (repo dirs keep their old URL via redirect). Sevenzippy depends on package `xzippy` aliased as `lazippier`; the bcj/aes renames still land in PR #14's direction when resumed.
- Decode engine stack (2026-11-30): lazippy owns the LZMA decode path (native range coder + state machine + ring dict, decode-v2-optimized, LZMA2 chunk layer with reset semantics); xzippy's LZMA2 decode rides lazippy's primitives (JackDanger/xzippy#4). Encode remains the lzma-rust2 wrapper while the native encoder (lazippy PR #3) is measured against census targets.
- CLI (src/cli.rs): `a` / `x` / `e` / `l` / `t` commands live on the one-shot library path (`ArchiveBuilder` / `Archive::parse`+reader). `a` takes `-mMETHOD` (copy, lzma, lzma2, deflate, deflate64, bzip2, ppmd), default LZMA; the reader maps file entries onto SubStreamsInfo sub-streams, so solid bundles (numUnpackStreams > 1, sizes-with-inferred-last, kCrc) and directory/empty-file entries list, test, and extract (one same-path as the oracle harness — the census and future benches drive this binary).
- Folder-shared decode (2026-12-01): `x`/`e`/`t` and `ArchiveReader::extract_all[_parallel](_with_password)?` fold member files into one decode job per folder — a solid bundle's shared folder is decoded once per call (it was once per member), members slice their sub-stream ranges out of the cached output; byte-exact vs the per-file path, pinned by the decode-count tap tests (`extract_all_decodes_each_solid_folder_once`, `extract_all_parallel_also_decodes_each_folder_once`) and `t` now rides the same fan-out route.
- Census (scripts/census/): frozen-box 7zippy-vs-7zz comparison over silesia + the sha-pinned squishy core, matched settings (`-m0=lzma2 -md=1m -mx=5` ↔ `-mlzma2:1m`), interop checks both ways, JSONL output. Receipts from each census run live under `docs/board/sprint-*/`.
