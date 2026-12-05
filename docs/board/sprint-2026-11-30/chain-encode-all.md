# Chain-through-queue receipt (`perf/chain-encode-all`, 2026-12-02)

Question: do the *sibling* coder chains adopt `encode_all` productively —
do BCJ/Delta-head chain folders ride the same fragment-queue route
`Lzma2Coder` has since #60, and does the queue beat the serial chain route
at the same CPU budget on the census chain shapes? Finding: **yes — the
boundary clears with margin** (queue 22–31 % earlier on both duty shapes,
both windows).

## The hook (what changed)

`src/pipeline/chain.rs` (new): `ChainCoder` — a head filter (`PreStage`:
BCJ arm/arm-thumb/ppc/ia64/sparc/x86, or `Delta(dist)`) composed under one
`Lzma2Coder`, implementing `Coder::encode_all` (the #60 hook) plus the
two-coder one-bond folder builders (`encode_chain_folder`,
`encode_chain_folders_batched[_with]`). Routes mirror `Lzma2Coder`'s:

- knob off: per-file serial — the filter once over the file, then one
  LZMA2 encode call (the fan-out's per-file shape, the A/B's serial side).
- knob on: the fragment framer — files split at xzippy's chunk rule
  (`XZIPPY_PAR_CHUNK` floor 64 KiB, else `max(4 MiB, 2×dict)`), each
  fragment's head-filter pass runs INSIDE the fragment pool (one pass per
  fragment, filter input limited to its own fragment bytes — the locality
  the design notes name), then the filtered fragments feed THE SAME
  fragment-queue route (`encode_7z_with_fragment_queue`); the splice
  drops each fragment's trailing `0x00` and appends one `0x00` per file
  (the assembly xzippy's own queue performs).

Per-lane soundness of per-fragment filtering (pinned in unit tests):

- **arm / arm-thumb / ppc / ia64 / sparc**: stateless per buffer —
  a fragment session at `pc` = fragment offset reproduces the whole-file
  pass's own span bit-identically. The framer refines the chunk rule down
  to the lane's instruction alignment (4 / 2 / 4 / 16 / 4) so a boundary
  never splits an instruction.
- **delta(dist)**: the filter carries `dist` bytes of state; each
  fragment's session seeds with the previous fragment's last `dist` raw
  bytes (`filter(tail ++ frag)[tail.len()..]`), which reproduces the
  whole-file pass's span bit-identically — so any `dist` works at any
  chunk size (e.g. `delta:5` over 16 KiB fragments).
- **x86**: the conversion-table `prev_mask` carries across the file and
  no per-fragment session can reconstruct it from fragment-local bytes —
  the framer filters each x86 file in ONE serial pass up front
  (bit-identical to the serial route by definition, pinned at 90 KiB × 3
  files), then its LZMA2 fragments still ride the queue.

`cmd_add` rides the #58 budget table unchanged: `-m0=<filter>
-m1=lzma2[:dict]` (7zz's filter-chain syntax; `bcj`/`x86`, `arm`, `armt`,
`ppc`, `ia64`, `sparc`, `delta[:DIST]`) drives the chain's `encode_all`
when the knob owns the budget, and the per-file fan-out with the chain's
serial `encode` when it does not. Every other coder's route is
byte-identical (the single-coder path is untouched).

## Gates

| gate | result |
|---|---|
| `cargo test --workspace` | 242 passed / 0 failed / 2 ignored (was 230 + 12: 8 chain unit tests incl. the two pre-coder pins, 4 layer5 oracle rows) |
| `make oracle-check` (vendored 7zz on PATH) | exit 0 (full battery, layer7 skipped per the makefile) |
| fmt + clippy `-D warnings` | green |
| fuzz chain seeds through the new hook | seeds replay clean (18 seeds); 60 s evolve clean (679 runs, no panic) |
| A/B boundary ≥ +10 % encode wall on ARM/BCJ duty | **cleared — 22–31 %** (below) |

The two required pre-coder pin tests:
`bcj_prefiltered_fragment_equality_vs_single_pass` (ARM fragment sessions
== one whole-file pass, blurred to the same chunk boundaries) and
`filter_byte_identity_per_fragment_boundary` (delta:3 over 256-byte
chunks — distance NOT dividing the chunk — every boundary's seeded
fragment bytes equal the single-pass span, plus the spliced concat ==
the single pass).

## A/B receipt — the census chain shapes

8-member census bundle (the 8 smallest silesia+squishy members —
armexe.elf, winexe.exe, minjs.min.js, engine.wasm, symbols.dwarf, xml,
ooffice, photo.jpg — the .elf/.exe/.min.js class-of-duty shapes —
28,790,096 B), `taskset -c 0-3`,
median-of-3 interleaved (A B B A per window) × 2 windows,
`-m0=<filter> -m1=lzma2:1m` on both sides —
serial = knob off (per-file fan-out: serial filter + one LZMA2 encode
per file), queue = `XZIPPY_PAR_THREADS=4 XZIPPY_PAR_CHUNK=3145728`
(the census bundle cell's chunk) so the chain's `encode_all` owns the
4-CPU budget. Rows: `data/chain-ab-v1.jsonl`; stdout receipt archived in
the PR body.

| shape ("-m0") | serial med | queue med | queue earlier | bytes serial | bytes queue |
|---|---|---|---|---|---|
| arm | 4.013 s | 2.770 s | **31 %** | 12,489,370 | 12,515,106 |
| arm (w2) | 3.548 s | 2.657 s | **25 %** | 12,489,370 | 12,515,106 |
| bcj | 3.567 s | 2.758 s | **22 %** | 12,076,178 | 12,105,277 |
| bcj (w2) | 3.645 s | 2.562 s | **29 %** | 12,076,178 | 12,105,277 |

Engine reference on the same bundle, same taskset cap, `-mx=5`:
7zz `lzma2` 1.697 s / 12,489,220 B; 7zz `arm` chain 1.531 s / 12,589,208 B;
7zz `bcj` chain 1.534 s / 12,187,699 B. The queue-route ratio band
against 7zz's own chain rows: ours 12.515 MB vs 7zz 12.589 MB (arm) and
12.105 vs 12.188 MB (bcj) — at parity or smaller; the splice rows cost
+0.2 % bytes vs our serial route (multi dict-reset chunk heads), the
same band xzippy's own framing carries.

**Decision: LAND.** The boundary clears ≥ +10 % on both duty shapes in
both windows (22/25 % arm, 22/29 % bcj — med-of-3 interleaved). The
decode side is untouched (the queue route changes only the LZMA2 chunk
layout inside each folder; `t`/`x` ride decode_chain unchanged, pinned by
the existing chain decode tests and the 7zz interop rows). The census
receipt for the chain rows (a `-m0=arm -m1=lzma2:1m` fanout cell in
scripts/census/run.sh) rides the next patrol if the ratio/wall bands
hold — the infra shape is `chain_ab.sh` in-tree now.
