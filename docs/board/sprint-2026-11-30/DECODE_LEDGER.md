# DECODE_LEDGER.md — the decode campaign's receipts, one scannable page

Full context in this directory's README (census v1–v18 + the fuzz harness).
The ledger below is the campaign's decode-optimization story: every lever
named, measured, and closed with the code the census rows ride on.

## The wall gap

`native (lazippy) ≈ 105 MiB/s` vs `lzma-rust2 wrapper ≈ 117 MiB/s` on the
2 MiB decode sample; vs 7zz, per-member decode rows land 1.24–1.60×
(aarch64 receipts recomputed) / 1.13–1.26× (x86_64 runner cells); the bundle rows decode **0.82–0.94× of 7zz on the 2-CPU runner cells**
(v14–v16; the box curve reads 1.38–1.68× — census v17/v18, and 1.38× in
v20) after the extract fan-out work.

## Arithmetic identity (#9 — emit-census)

`src/bin/emit_census.rs` compiles both engines through one binary; the
literal-walk emit ties instruction-for-instruction (17 in-loop ins, no
spills, same chain ≈9–12 cyc/bit; issued work ties within ~3%). The residual
wall difference between routes is between the chain-bound and slack-bound
readings, measurable only with root PMU. Receipts #1–#8 form the chain.

## The receipts

| # | title | verdict |
|---|---|---|
| 1 | literal-loop structural port (wrapper's whole loop) | NO-GO −4.7% |
| 2 | dict/out write shape (bulk flush) | NO-GO +0.45% (band noise) |
| 3 | rc byte source (owned buffered port) | NO-GO +0.60% |
| 4 | call boundaries (#[inline(always)] removal) | NO-GO −2.25% |
| 5 | LTO tier (thin / no-LTO) | NO-GO ±1% (fat already banked) |
| 6 | PGO (`-Cprofile-use`, 121 s training) | NO-GO +1.9% recorded |
| 7 | gated asm on the probability-bit lane | STOP at feasibility (emit = hand-written floor) |
| 8 | speculative/MSD family: census E[K] | NO-GO #10 (E[K]=2.13 vs ≥4.0) |
| 9 | §8.1: position-majored/prev-byte-run tables | NO-GO #11 (run class massless: 99.55%) |
| 10 | matched-literal lane dilution | NO-GO #12 (pooled 2.09; weights 1.61) |
| 11 | match-path tree windows (31% of rc) | NO-GO #13 (E[K]=1.11/walk) |
| 12 | warm-dict fragments | HOLD #14a (−10..12% wall vs +0.16% bytes) |

## What actually moved the wall

- chunk-parallel encode framing (xzippy#11), fragment-granular queue
  (xzippy#12), CPU-budget coordination (7zippy#58/#60): encode 1.93× →
  1.44× at 4 CPUs (box), decode bundle rows 0.82–0.94× of 7zz on runners.
- extract fan-out parity (7zippy#50): `t` rides the parallel batch decode
  path, folder jobs claim largest-first.
- thread count inside the encoder moved everything; inside the decoder the
  format's carry chain is the wall (receipts 1–12).

## Instruments this campaign left in-tree

- `examples/decode_attr.rs` (`decode-attr`) — per-class bit counters; the
  ledger's weights.
- `examples/spec_depth.rs` (`spec-attr`; `--h81/--c2/--c3`) — speculative
  depth measurement per lane; the legality arithmetic replay-identical.
- `src/bin/emit_census.rs` — dual-engine instruction census; the emit
  identity proof.
- `benches/encode_native.rs` — depth sweep + census-5mib wall groups;
  `LAZIPPY_BYTES_ONLY` byte checks.
- fuzz targets ×7 — the container/codec/chain surfaces; two real finds
  (lc=0 shift UB, unsized-walk OOM), both fixed upstream, quarantined
  gates committed.

## Reopening the family

The 7zippy receipt #10 §8 names the arithmetic to reopen the per-lane
window: a hypothesis class lifting mass-weighted E[K] to ≥ ~4 with a
prepare-cost proof; #11–#13's instruments measure any new candidate in
minutes. The cross-tree legality route (I3, cross-row windows) stays the
only unprobed route — recorded as a legality/theory question, not a
measurement gap.

## What a next campaign can lift today (bounded, receipted)

- warm-dict fragments when lazy seed insertion lands in a match finder
  (instrument: the `XZIPPY_PAR_WARM` branch, holds −10..12% wall vs
  +0.16% bytes);
- sibling coders adopting `encode_all` (BCJ/delta chains through the
  queue route) — CLOSED 2026-12-05: `src/pipeline/chain.rs` composes the
  head filter under one LZMA2 coder and implements `Coder::encode_all`;
  census v20 carries the chain lanes + thread-scaling cell
  (`data/census-v20-chain-lanes.jsonl`);
- fuzz breadth on the sibling crates' own encode APIs;

## Where the remaining decode walls live (adversarial review F50)

The LZMA campaign owns the range-coder walls; census v19/v20 also carry
decode rows for the other codec lanes the ledger does not attribute:
bzip2 1.75×, deflate64 1.61×, bcj family 1.50×, delta 1.55×, aes_lzma2
2.11× (up to 2.52× on symbols.dwarf), and the chain lanes' 1.44–1.56×

The AES row has since been attributed and cut: aeszippy#3 (2026-12-05,
the F50 sibling-ask campaign) split the wall as 69% software SHA-256 KDF
+ 25% software AES-CBC and moved the RustCrypto deps to the
runtime-hardware-dispatch versions; the umbrella re-verified the lane at
1.35× geomean on the frozen box (v20b addendum receipt — within the
LZMA lanes' 1.24–1.60× class). The gzippy deflate64 campaign (the other
sibling ask) landed a table-driven decoder at 0.47× of 7zz on its box —
pending the umbrella re-verify on the frozen receipt round.
(bundle-chain decode 2.14×/2.19× at full width). Candidate levers for a
sibling-roots campaign, none measured here yet: lockzippy's AES decrypt
loop vs 7zz's C impl (armv8 AES/SHA extensions unexploited?), bzippy2's
block decode, gzippy's deflate64 tree walk, the bond-graph chain decode's
double-buffer + one full-stream clone per coder hop
(src/pipeline/mod.rs decode_chain), and per-folder one-worker decode vs
7zz's container chunking. The numbers are receipted (v19/v20); the
attribution is not — the same recipe the LZMA ledger ran (census cell →
bit-class weights → emit identity) opens it.
- PPMd/BZip2 archive seeds beyond codec-good form — CLOSED 2026-12-05:
  `fuzz_decode_chain`'s lane selector widened 16 → 32, new archive-level
  lanes ppmd / bzip2 / deflate / deflate64 with 4 committed lane seeds;
  90 s ASAN receipt clean (1,491 runs). Two surviving rows for the next
  campaign: the warm-dict fragments branch (XZIPPY_PAR_WARM) and the I3
  cross-tree legality route (still recorded as a legality/theory
  question).
