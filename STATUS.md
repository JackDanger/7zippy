# 7zippy STATUS

**Current focus:** Census receipts v6–v11 are the instrument: three-arch same-commit anchor (aarch64 box + x86_64 + macOS-arm64 runners), thread-scaling fan-out cell live with runner receipts, and the v11 bundled-decode row's overhead class is closed by the CLI fix (folder-serial `t` → parallel fan-out; aarch64 bundled decode 616→280 ms, us/7zz 1.57×-solid-era rows aside, the residual is the per-member decode engine tier 1.26–1.59×). The active slices: lazippy decode engine tier (decode-v3 codegen), LZMA2 chunk-parallel encode, folder-decode sharing is landed and receipted. **Solid archives now parse** (#46: 0x17 trailing-End tolerance + real SubStreamsInfo bookkeeping; 226/0 with the pinned solid fixture) — file-coverage axis closes on the real-world bundle shape. The cheap structural decode-lever family is closed with receipts (literal-loop −4.7%, dict/out bulk +0.45%, rc byte source +0.60%, call boundaries −2.25%); the ~10% wrapper gap points at body-level codegen detail (gated asm on the probability-bit lane, 1536-vs-2048 B literal rows, PGO/LTO). Encode census-flip is measured closed (no depth satisfies both bands; census keeps the wrapper route; the deeper unlock is the match-finder shape). Ratio rows 0.999; encode-faster-than-7zz on x86 receipts (0.90–0.93×).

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
- Folder-shared decode (2026-12-01): `x`/`e`/`t` and `ArchiveReader::extract_all[_parallel](_with_password)?` fold member files into one decode job per folder — a solid bundle's shared folder is decoded once per call (it was once per member), members slice their sub-stream ranges out of the cached output; byte-exact vs the per-file path, pinned by the decode-count tap tests (`extract_all_decodes_each_solid_folder_once`, `extract_all_parallel_also_decodes_each_folder_once`). `t` rides the same fan-out route at full width now (`available_parallelism`, it was pinned to 1 worker — the census-v11 bundled-decode row 616 ms vs 7zz 156 ms measured this: decode total was folder-serial). Batch workers claim folders dynamically, largest-folder-first (LPT on unpack size), so an oversized folder (e.g. photo.jpg on the census bundle) starts at t=0 instead of behind a small job; a member spanning its whole folder (the folder-per-file shape `a` writes, and all single-file archives) hands over the folder decode buffer instead of copying it. Post-fix bundled decode at 4 CPUs: 280 ms vs 7zz 152 (1.85×; residual = per-engine decode speed on the heavy members, the per-member decode rows' 1.26–1.59× class). `7ZIPPY_DEBUG_EXTRACT=1` prints the per-phase/per-folder timing instrument.
- Census (scripts/census/): frozen-box 7zippy-vs-7zz comparison over silesia + the sha-pinned squishy core, matched settings (`-m0=lzma2 -md=1m -mx=5` ↔ `-mlzma2:1m`), interop checks both ways, JSONL output. Receipts from each census run live under `docs/board/sprint-*/`.
