# 7zippy STATUS

**Current focus:** Census receipts v6–v9 (aarch64 median-of-N + x86_64 + macOS-arm64 runner rows, same-commit three-arch anchor) are the instrument; the cheap structural decode-lever family is closed with receipts (literal-loop −4.7%, dict/out bulk +0.45%, rc byte source +0.60%, call boundaries −2.25% — none landed; the ~10% wrapper gap points at codegen detail inside the bodies). Remaining decode candidates: differential-gated asm on the probability-bit lane, the 1536-vs-2048 B literal-row codegen question, PGO/LTO on the census binary. Native LZMA1 encode is production (+0.08% ratio, 1.35× speed); LZMA2 native encode is ratio-parity behind `native-lzma2-encode` but ~9× wall — priced-tier wall-cost reduction (priced.rs `refresh_prices`/`refresh_len_row`/`price_len_row`) is the active encode lever. Thread axis: CLI fan-out live; chunk-parallel decode stays a tracked Phase-2 item.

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
- CLI (src/cli.rs): `a` / `x` / `e` / `l` / `t` commands live on the one-shot library path (`ArchiveBuilder` / `Archive::parse`+reader). `a` takes `-mMETHOD` (copy, lzma, lzma2, deflate, deflate64, bzip2, ppmd), default LZMA; extraction refuses multi-file-per-folder archives for now (one same-path as the oracle harness — the census and future benches drive this binary).
- Census (scripts/census/): frozen-box 7zippy-vs-7zz comparison over silesia + the sha-pinned squishy core, matched settings (`-m0=lzma2 -md=1m -mx=5` ↔ `-mlzma2:1m`), interop checks both ways, JSONL output. Receipts from each census run live under `docs/board/sprint-*/`.
