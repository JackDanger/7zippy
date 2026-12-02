# 7zippy STATUS

**Current focus:** Census receipts v6–v14 are the instrument: three-arch same-commit anchor (aarch64 box + x86_64 + macOS-arm64 runners), thread-scaling fan-out cell live with runner receipts, chunk-parallel in-file encode landed (xzippy#11) and riding the census cell, bundled decode **0.94× of 7zz on the runner** (v14) and 1.83× on the box curve. **Solid archives parse** (#46: 0x17 trailing-End tolerance + real SubStreamsInfo bookkeeping; fixture-pinned, 228/0). The decode-lever ledger is complete with eight measured receipts (literal-loop −4.7%, dict/out bulk +0.45%, rc byte source +0.60%, call boundaries −2.25%, compile-profile flat, PGO +1.9% recorded-not-landed, gated-asm lane feasibility ≈0 — see docs/board/sprint-2026-11-30/): within this decoder architecture the per-member tier against 7zz (1.12–1.45×) needs a structural redesign (e.g. multi-symbol table decode) — documented as the residual. The encode census-flip is measured impossible at the priced tier's current match-finder shape; lighter encode unlocks: CLI encode worker budget now shares the CPU budget with xzippy's chunk fan-out (XZIPPY_PAR_THREADS aware), matching the v14 receipt's named residue. Ratio rows 0.994–0.999; encode-faster-than-7zz on x86 receipts.


**Phase 1 exit criterion** (user-set, 2026-05-13): every codec row reaches **Decode=✅, Encode=✅, Oracle=✅**. Streaming, Bench, and Fuzz columns are not part of the Phase 1 gate.

| Coder | Crate | Decode | Encode | Streaming | Oracle | Bench | Fuzz |
|---|---|---|---|---|---|---|---|
| Container header | 7zippy | ✅ | ✅ | n/a | ✅ | ✅ | 🟡 |
| EncodedHeader (0x17) | 7zippy (in-tree) | ✅ | n/a | n/a | ✅ | ⬜ | 🟡 |
| Copy | 7zippy (in-tree) | ✅ | ✅ | ✅ | ✅ | ✅ | ⬜ |
| LZMA | lazippy (native decode) | ✅ | ✅ (wrapper) | ⬜ | ✅ | 🟡 | 🟡 blocked-fix |
| LZMA2 | xzippy (native chunk walk over lazippy) | ✅ | ✅ | ⬜ | ✅ | 🟡 | 🟡 |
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
- Encode work queue: when XZIPPY_PAR_THREADS is engaged and the coder is batched (LZMA2), cmd_add drives xzippy's fragment-granular queue (encode_7z_with_fragment_queue) across the whole multi-file set (the scheduling-granularity fix from census v15); other coders keep the worker-budget fan-out.
- `make status` → runs `scripts/status.sh` which extracts the "Current focus" line and the next ⬜ row.
- Pre-commit hook warns if a PR touches `src/` but not `STATUS.md`.
- Each sibling crate ships its own internal `STATUS.md` for piece-level state (range coder, literal decoder, etc.) — the umbrella table is codec-level only so it stays scannable.
- Upstream sibling renames 2026-05-18: lazippier→xzippy, jumpzippier→bcjzippy, lockzippy→aeszippy (repo dirs keep their old URL via redirect). Sevenzippy depends on package `xzippy` aliased as `lazippier`; the bcj/aes renames still land in PR #14's direction when resumed.
- Fuzz harness (2026-12-02, `fuzz/` — libFuzzer over the public lib API): `fuzz_parse` (parse never panics), `fuzz_parse_extract` (parsable archives also decode through `extract_all`, errors stay wrapped), `fuzz_parse_extract_solid` (the ≥2-unpack-stream shape driving the PR #46 sub-stream bookkeeping). Seeds: fixture archives + one `a`-built multi-file archive + a census archive head + hex garbage; runs use `RUSTUP_TOOLCHAIN=nightly` (the repo pins stable) and `ASAN_OPTIONS=detect_leaks=0` in containers. First receipt: `fuzz_parse` clean over ~3.1 M execs; extract targets found one distinct panic class — lazippier's `literal_sub_index` shift-right overflow on a crafted LZMA2 folder (`engine.rs:402`, 19 quarantined inputs in `fuzz/crashes/`) — the fix belongs to lazippier and is a follow-up slice.
- Codec-side fuzz targets (2026-12-02, this slice): `fuzz_lzma2_chunks` (lazippier's `decode_7z` LZMA2 chunk walk: any byte stream yields `Ok` or a clean `Err`, props byte rides the input) and `fuzz_lzma_stream` (lazippy's public raw `.lzma` decode over a rebuilt 13-byte header: the sized path *and* the `u64::MAX`-marker `decode_to_marker` path both ride the input). Seeds per target: 17 `encode_7z`-built real streams + garbage-tail + truncation shapes. 120 s receipt: `fuzz_lzma2_chunks` clean (29,241 execs ≈ 242/s, 161 run-grown units discarded, no artifacts); `fuzz_lzma_stream` found one distinct OOM class — libFuzzer `malloc(2147483648)` in `<RawVec<u8>>::grow_one` ← `dict.rs:100 push_literal` ← `engine.rs:288 decode_literal` ← `engine.rs:231 decode_to_marker` ← `decode/mod.rs:110 decode_unsized`: a marker-less unsized stream (size field `= u64::MAX`, no end marker in the range-coded stream) walks the zero-padded `RangeDecoder` forever with no output bound — quarantined as `crashes/fuzz_lzma_stream_unsized_walk_unbounded_alloc_01.bin` (sha256 1ec8bc62…8cea0); the fix belongs to lazippy (bound the unsized walk's output growth), not one-line in 7zippy, so the LZMA row's Fuzz cell is 🟡 blocked-fix and the LZMA2 row stays 🟡 harness-landed.
- Decode engine stack (2026-11-30): lazippy owns the LZMA decode path (native range coder + state machine + ring dict, decode-v2-optimized, LZMA2 chunk layer with reset semantics); xzippy's LZMA2 decode rides lazippy's primitives (JackDanger/xzippy#4). Encode remains the lzma-rust2 wrapper while the native encoder (lazippy PR #3) is measured against census targets.
- CLI (src/cli.rs): `a` / `x` / `e` / `l` / `t` commands live on the one-shot library path (`ArchiveBuilder` / `Archive::parse`+reader). `a` takes `-mMETHOD` (copy, lzma, lzma2, deflate, deflate64, bzip2, ppmd), default LZMA; the reader maps file entries onto SubStreamsInfo sub-streams, so solid bundles (numUnpackStreams > 1, sizes-with-inferred-last, kCrc) and directory/empty-file entries list, test, and extract (one same-path as the oracle harness — the census and future benches drive this binary).
- Folder-shared decode (2026-12-01): `x`/`e`/`t` and `ArchiveReader::extract_all[_parallel](_with_password)?` fold member files into one decode job per folder — a solid bundle's shared folder is decoded once per call (it was once per member), members slice their sub-stream ranges out of the cached output; byte-exact vs the per-file path, pinned by the decode-count tap tests (`extract_all_decodes_each_solid_folder_once`, `extract_all_parallel_also_decodes_each_folder_once`). `t` rides the same fan-out route at full width now (`available_parallelism`, it was pinned to 1 worker — the census-v11 bundled-decode row 616 ms vs 7zz 156 ms measured this: decode total was folder-serial). Batch workers claim folders dynamically, largest-folder-first (LPT on unpack size), so an oversized folder (e.g. photo.jpg on the census bundle) starts at t=0 instead of behind a small job; a member spanning its whole folder (the folder-per-file shape `a` writes, and all single-file archives) hands over the folder decode buffer instead of copying it. Post-fix bundled decode at 4 CPUs: 280 ms vs 7zz 152 (1.85×; residual = per-engine decode speed on the heavy members, the per-member decode rows' 1.26–1.59× class). `7ZIPPY_DEBUG_EXTRACT=1` prints the per-phase/per-folder timing instrument.
- Census (scripts/census/): frozen-box 7zippy-vs-7zz comparison over silesia + the sha-pinned squishy core, matched settings (`-m0=lzma2 -md=1m -mx=5` ↔ `-mlzma2:1m`), interop checks both ways, JSONL output. Receipts from each census run live under `docs/board/sprint-*/`.
