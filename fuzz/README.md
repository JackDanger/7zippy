# Fuzz harness — container parser + codec decoders

libFuzzer targets over `sevenzippy`'s public library API, plus — since the
`fuzz/codec-decode` slice — the sibling crates' public decode APIs
(the craftable attack surface behind `t`/`x`) and — since the
`fuzz/codec-rows-closeout` slice — the four remaining codec decode
surfaces behind one multi-surface target:

| target | calls | gate |
|---|---|---|
| `fuzz_parse` | `Archive::parse(bytes)` | parse must never panic — garbage returns a clean `Err` |
| `fuzz_parse_extract` | `Archive::parse` → `reader().extract_all()` | decode every parsable archive; extraction errors stay wrapped, only panics count |
| `fuzz_parse_extract_solid` | `Archive::parse` → `header().main_streams` (+ `num_total_unpack_streams >= 2` gate) → `file_substream_slots()` → `extract_all` | drives the PR #46 sub-stream bookkeeping (multi-folder / solid folders); single-stream archives return early |
| `fuzz_lzma2_chunks` | `xzippy::decode::decode_7z(stream, &props_byte, unpacked_size)` — the LZMA2 chunk walk behind `pipeline::lzma2::decode` | any byte stream yields `Ok` or a clean `Err`; the props byte (dict-size code) rides the input |
| `fuzz_lzma_stream` | `lazippy::decode::decode(.lzma-file)` over a rebuilt 13-byte header (props byte raw; dict/size folded ≤ 8 MiB in-harness) | any byte stream yields `Ok` or a clean `Err`; the sized and `u64::MAX`-marker (`decode_to_marker`) paths both ride the input |
| `fuzz_decode_chain` | `ArchiveBuilder`-built chain archive → input-driven mangle (XOR patch program + tail truncation) → `Archive::parse` → `reader().extract_all()` (+ `extract_all_with_password` when the parsed folder set holds an AES coder) | the folder-decode dispatch behind chained-coder folders (generic `decode_chain` + the dedicated BCJ2 / AES routes); clean `Err` or successful decode only — panics/UB are the finding |
| `fuzz_codec_streams` | byte 0 picks the surface (`% 4`): `pippyzippy::decode` (PPMd7), `bzippy2::decode`, `gzippy::deflate_decode` (raw deflate), `gzippy::decompress_deflate64` | the four remaining codec decode surfaces, each fuzzed whole-input; `Ok` or a clean `Err` on any stream — panics/UB are the finding |

The codec targets ride the same path deps the root crate uses
(`../../lazippy`, `../../lazippier` — anchored at this repo's parent, which is
exactly what `scripts/checkout_siblings.sh` lays out for CI; `fuzz_codec_streams`
adds `../../pippyzippy` and `../../bzippy2` the same way, while gzippy stays
registry-resolved on version 0.8 exactly like the root crate — checkout_siblings
does not clone it). The harness
keeps back only caller-side resource policy (dict + declared-size caps; for
PPMd a props fold to order 2..=64 / model mem rungs ≤ 1 MiB and an output
gate of ≤ input.len() × 16 — `pippyzippy::decode` takes the unpacked length
as an argument and allocates the whole output inside the crate, so that
clamp is the allocation gate for arbitrary props); the
walkers themselves stay fully input-driven. Seeds per codec target: streams
built with the repo's own `encode_7z` writers + garbage-tail and truncation
shapes; for `fuzz_codec_streams`, 67 per-surface streams built with each
sibling's own public encoder (`pippyzippy::encode`, `bzippy2::encode`,
`gzippy::deflate_encode`, `gzippy::compress_deflate64`) over
repeat/identical/pseudo-random/small/empty shapes plus truncation, head
clobber and garbage — every pristine seed round-trips through the same
decode call the harness makes before it is committed.

The chain target (`fuzz_decode_chain`, the `fuzz/decode-chain` slice) drives
the *archive* route instead: byte 0 of the input picks 1 of 32 bounded
CoderSpec lanes (copy; lzma2; lzma; memory-safe pairs — copy→copy,
delta→copy, delta→lzma, delta→lzma2; BCJ x86 / ARM / ARM-Thumb / PPC / IA64
/ SPARC before lzma2; x86 before raw lzma; BCJ2 four-stream; AES+LZMA2
(bit 5 of byte 2 picks between the bare pair and AES over the BCJ→LZMA2
chain); 2026-12-05 decode-ledger extension: the codec-breadth singles ppmd,
bzip2, deflate, deflate64 — the archive-level seeds row `fuzz_codec_streams`
only covered codec-good form for; lanes 20..31 fall back to copy),
byte 1 the level over bounded dicts (64 KiB–1 MiB) and delta distances
(1–8 — the harness cap sits far under `DeltaCoder`'s own spec clamp of 256),
byte 2 the shape (patch steps 0–7 + tail truncation none/7-8/3-4/1-2), and
bytes 3.. are both the live payload (rebuilt through `ArchiveBuilder` each
exec, ≤ 4 KiB) and the patch program — 3-byte `(offset LE u16, xor-value)`
steps applied to the built archive before parse. Zeroed shape bytes keep the
archive pristine, so seeds land the corpus directly on the deep chain-decode
paths.

## Run

```bash
cargo fuzz run fuzz_parse             -- -max_total_time=120
cargo fuzz run fuzz_parse_extract     -- -max_total_time=120
cargo fuzz run fuzz_parse_extract_solid -- -max_total_time=120
cargo fuzz run fuzz_lzma2_chunks      -- -max_total_time=120
cargo fuzz run fuzz_lzma_stream       -- -max_total_time=120
cargo fuzz run fuzz_decode_chain      -- -max_total_time=120
cargo fuzz run fuzz_codec_streams     -- -max_total_time=120
```

- Build needs nightly (`rustup toolchain install nightly --profile minimal`)
  and `cargo install cargo-fuzz`. This crate is its own workspace
  ("standalone" `[workspace]` below); the repo pins stable via
  `rust-toolchain.toml`, so runs must override it:
  `RUSTUP_TOOLCHAIN=nightly cargo fuzz build`. A plain `cargo build` at the
  repo root never touches this crate (root manifest excludes `fuzz`).
- Default sanitizer is ASan. In containers, leak detection reports
  unrelated runtime leaks; `ASAN_OPTIONS=detect_leaks=0` silences that
  noise class.
- After a run reports a panic, reproduce one input at a time:
  `RUST_BACKTRACE=1 cargo fuzz run <target> <artifact>`.
- Seed corpus (`fuzz/corpus/<target>/`, committed): the fixture archives
  (`corpora/fixtures/archives/*.7z`), one multi-file archive built by this
  repo's `7zippy a`, a 4 KiB head of a census bundle, and hex garbage
  (signature-only/leading-garbage shapes); for `fuzz_decode_chain`: 18
  lanes/shape seeds — every prospective chain archive round-trips through
  the repo's own writer + parser before it becomes a seed, two payloads ride
  7zz-crafted chain archives (`-m0=delta:3 -m1=lzma2:d=64k`,
  `-m0=bcj -m1=lzma2:d=64k`), plus one truncated-tail seed and one
  header-garbage patch pod. Run-grown units are discarded before committing
  — the committed seeds are the reproducible floor.

## Crash protocol (this slice's receipt)

A crashing input lands in `fuzz/crashes/` **committed** (it must not vanish
with /tmp), with the exact input + backtrace recorded in the PR body and
here, and the affected `STATUS.md` Fuzz cell goes 🟡 blocked-fix — fixes are
a follow-up slice unless trivially single-line against a dev-owned repo.

First probe (2026-12-02, ~120 s per target):

- `fuzz_parse`: **clean** — 3,111,187 execs (~25.7k/s), cov 1713, no crash.
- `fuzz_parse_extract`: 1 distinct panic class, 2 triggering inputs.
- `fuzz_parse_extract_solid`: same panic class, 17 triggering inputs.
- The class: `panicked at lazippier/src/decode/engine.rs:402:15: attempt to
  shift right with overflow` in `literal_sub_index`, reached from
  `sevenzippy::pipeline::lzma2::decode` → `lazippier::decode::decode_7z`
  (`decode_literal`/`decode_chunk`/`decode_chunk_stream`). A crafted
  end-header LZMA2 folder coder with mutated props drives a sub-index shift
  past the exponent. Inputs: `fuzz/crashes/*.bin` (all < 1 KiB, valid
  signature header, mutated end header; e.g.
  `fuzz_parse_extract_shr_overflow_lzma2_literals_01.bin` = the first
  artifact, sha256 c04da0a21637…506b). The fix belongs to lazippier (validate
  the prop or wrap the shift upstream of `literal_sub_index`) — out of this
  repo's slice, tracked as a HIGH PRIORITY follow-up. Follow-up state: the
  lazippier fix branch (`fix/literal-sub-index-lc0`, commit 24db3d3) exists in
  the dev tree; it was not merged to lazippier main at probe time.

Second probe (2026-12-02, the codec targets, ~120 s each):

- `fuzz_lzma2_chunks`: **clean** — 29,241 execs (~242/s), 161 run-grown
  units (discarded), no crash, no artifacts. The seeds cover real
  `encode_7z` streams with multiple chunk shapes (dict-reset, stored, plain
  LZMA chunks) plus garbage tails and truncations.
- `fuzz_lzma_stream`: 1 distinct **OOM class**, 1 triggering input
  (quarantined as `fuzz/crashes/fuzz_lzma_stream_unsized_walk_unbounded_alloc_01.bin`,
  sha256 1ec8bc62680e…8cea0 — 20 bytes: props byte 0x00, dict_le32
  `0x30000000`, size field `u64::MAX`, then 4 zero bytes).
- The class: `ERROR: libFuzzer: out-of-memory (malloc(2147483648))` in
  `<RawVec<u8>>::grow_one` (`alloc::vec::push`) ← `lazippy/src/decode/dict.rs:100`
  (`push_literal`) ← `lazippy/src/decode/engine.rs:288` (`decode_literal`) ←
  `lazippy/src/decode/engine.rs:231` (`decode_to_marker`) ←
  `lazippy/src/decode/mod.rs:110` (`decode_unsized`).
- Hypothesis: on an **unsized** `.lzma` stream (size field `= u64::MAX`, the
  classic end-marker convention), `decode_to_marker`'s only stop condition is
  the stream's own end-marker symbol. A stream that never reaches that
  symbol — e.g. an all-zeros range-decoder body, where `RangeDecoder` pads
  past the end with zeros — decodes literals forever, pushing bytes into the
  output vec with no bound. Growth in this artifact: 2 GiB output from a
  20-byte input. The fix belongs to lazippy (cap the unsized walk's output
  growth, e.g. against a caller-side bound or the range decoder's input
  consumption), not one-line against 7zippy — the LZMA row's Fuzz cell goes
  🟡 blocked-fix.

## Post-fix re-run for the codec-decode breadth (2026-12-02)

The `fuzz_lzma_stream` OOM class found in #64's first session is fixed at
the owner crate (lazippy#13: the unsized marker walk stops at
`UNSIZED_OUTPUT_CAP` = 1 GiB with a clean range-coder error). Re-run on
lazippy main with both patches:

- `fuzz_lzma_stream`: 9,046 runs in 121 s, clean — the quarantined
  20-byte input passes single-input runs (no allocation beyond the cap).
- `fuzz_lzma2_chunks`: 319,135 runs in 121 s, clean (no finding, as in #64).
- `fuzz_parse*` targets: all clean (see the post-#13 entry above).

The quarantined crash inputs stay committed as regression gates.

## Fourth probe — decode-ledger seeds row (2026-12-05, `fuzz/breadth-lanes`)

Closing the DECODE_LEDGER's "what a next campaign can lift today" row
"PPMd/BZip2 archive seeds beyond codec-good form (only fuzz_parse
surfaces)": `fuzz_decode_chain`'s lane selector widens 16 → 32 bounded
lanes. New lanes 16..19 build ppmd / bzip2 / deflate / deflate64
single-coder folders per exec through `ArchiveBuilder` (the same encoder
wrappers the census's codec lanes drive), so those codecs are now
exercised at the *archive* level — folder metadata, sub-stream bookkeeping
and the reader's single-coder route — with the same patch/truncate
mangling as every other lane; `fuzz_codec_streams` keeps owning their
codec-API surface. Lanes 20..31 fall back to copy so the selector stays
bounded. While landing this, the branch's union of the chain-aes hooks
was found missing one closing brace (the fuzz crate is its own workspace,
so workspace CI never compiled it) — fixed; the target had not been
buildable since that union.

- 4 new committed seeds (`fuzz/corpus/fuzz_decode_chain/chain_{
  ppmd,bzip2,deflate,deflate64}_archive_lane.bin`), each the lane bytes +
  payload text that build their own real archive per exec.
- 90 s ASAN receipt: **clean** — 1,491 runs over the extended corpus
  (1,397+4 seeds), no artifact, no panic/sanitizer hit; run-grown units
  discarded, the committed corpus stays tracked seeds + the 4 new ones
  (44 files = 40 tracked + 4 new).
- Sign-off build: `cargo fuzz build fuzz_decode_chain --sanitizer none`
  compiles with the widened selector; `-runs=4000` replay of the
  committed corpus crashes nothing (27 s).

## Third probe — the chained-coder lanes (2026-12-02, `fuzz/decode-chain`)

Sixth target `fuzz_decode_chain`: the harness builds a chain archive per
exec from the input's own live payload through `ArchiveBuilder` (16 bounded
CoderSpec lanes — copy / lzma / lzma2 singles, copy→copy, delta→copy,
delta→lzma, delta→lzma2, BCJ x86/ARM/ARM-Thumb/PPC/IA64/SPARC→lzma2,
x86→lzma, BCJ2 four-stream, AES+LZMA2), then the input's patch program +
truncation selector mangle the built bytes before
`Archive::parse → reader().extract_all()` (+ the password-routed pass only
when the parsed folder set actually holds an AES coder). Runnable with the
same nightly + `ASAN_OPTIONS=detect_leaks=0` recipe; no `7zz` needed for the
run itself.

- 120 s receipt: **clean** — 6,442 runs (~53/s), cov 6,540 / ft 17,888,
  corpus grew 18 seeds → 974 units (all run-grown units discarded; the
  committed corpus stays the 18 reproducible seeds), no artifacts, no
  panic/sanitizer hit.
- The lanes ride the generic `decode_chain` bond-graph walk (2-coder
  one-bond folders with dict sizes 64k/256k/1m riding the input) and the
  BCJ2 four-stream / AES+LZMA2 dedicated paths; mangled folder metadata and
  truncated tails ride the same parse → extract route the container targets
  already cover. Every mutated input ended in a clean `Err` or a successful
  decode — the folder-decode surface stayed solid behind the same write
  path that produces it.
- `STATUS.md` Fuzz cells for the BCJ ×6 / Delta / BCJ2 chain rows move
  ⬜ → 🟡 (harness-landed, clean); LZMA2 already rides 🟡.

## Fourth probe — the codec-streams surfaces (2026-12-02, `fuzz/codec-rows-closeout`)

Seventh target `fuzz_codec_streams`: one target, four scan surfaces behind a
byte-0 selector, closing the remaining sibling decode rows in `STATUS.md`:

- `pippyzippy::decode` (PPMd7): byte 1 folds to `(order, mem_size)`: order
  through ppmd-rust's valid band 2..=64, mem over four ladder rungs
  (1 MiB / 8 KiB / 64 KiB / 2048) — the caller-side stand-in for the props
  allocation class (`Ppmd7Decoder::new` validates mem in 2048..=u32::MAX-36
  and allocates the whole model up front, so raw props would drive a
  ~4 GiB allocation per exec). The output length is the API's explicit
  `uncompressed_size` argument — no callback form exists and the output
  buffer is allocated inside the crate before decoding — clamped to
  ≤ input.len() × 16 and 8 MiB (the gate bound the task prescribed; honest
  callers take a member's unpacked length from archive metadata). bytes 2..6
  ride the claimed size, bytes 6.. the stream.
- `bzippy2::decode` / `gzippy::deflate_decode` / `gzippy::decompress_deflate64`:
  whole-input over bytes 1.., no size parameter (self-terminating formats);
  nothing to gate.

67 committed seeds (the whole shared corpus
`fuzz/corpus/fuzz_codec_streams/`): ~17 per surface built with each
sibling's own encoder (repeat / identical-byte / pseudo-random / small /
empty / two-stream-bzip2 shapes + 64-byte garbage tails, 16-byte head
clobbers, three truncation points, BZh9-magic / stored-block /
reserved-block-type garbage, one selector-wrap seed per surface). Every
pristine seed round-trips through the exact harness call before commit; the
two over-ratio ppmd shapes (4 KiB zeros / 4 KiB repeats compress far above
16:1) decode as clean gated prefix-`Ok`s instead — the recorded effect of
the output gate, not an error class.

- 120 s receipt: **clean** — 17,821 runs (~147/s), cov 2,512 / ft 9,873,
  corpus grew 67 seeds → 784 units (all run-grown units discarded; the
  committed corpus stays the 67 reproducible seeds), empty artifacts, no
  panic / sanitizer hit. First-run NEW_FUNC lines confirm all four surfaces
  live (`ppmd_rust::internal::ppmd7::PPMd7::insert_node`,
  `gzippy::error::GzippyError::decompression` ctor, bzip2 block paths).
- `STATUS.md` Fuzz cells: PPMd / BZip2 / Deflate / Deflate64 move
  ⬜ → 🟡 (harness-landed, clean). Copy and AES move ⬜ → 🟡 on committed
  evidence of the existing paths rather than a new target: Copy is covered
  by the `fuzz_parse_extract` corpus's `copy_only.7z` / `copy_only_64k.7z`
  fixtures (7zz-generated Copy-coder archives, Copy asserted in
  `layer1_container.rs`, extract-driven by the container target every run)
  plus `fuzz_decode_chain`'s copy lane (`chain_copy_text.bin`, PR #66); AES
  is covered by `fuzz_decode_chain`'s AES+LZMA2 lane with the
  password-routed `extract_all_with_password` pass (`chain_aes_lzma2_text.bin`,
  PR #66). With that, no ⬜ remains in the `STATUS.md` Fuzz column.

## Fifth probe — the deterministic boundary sweeps (2026-12-09, `study/adversarial-gates`)

`fuzz/boundary/` — a sibling workspace (never built by root) running
DETERMINISTIC adversarial sweeps over the siblings' public APIs: truncation
at every offset for tiny fixtures, header/chunk-head/props bit-flips,
declared-size disagreements, the empty/all-ones corpora, the huge
no-marker raw LZMA walk, xzippy's four-decoder differential, the
bzippy2/libbzip2 twin, gzippy serial-vs-parallel, deltazippy in-place,
lockzippy CBC + every-offset ciphertext truncation, jumpzippy in-place per
ISA. Run: `cd fuzz/boundary && cargo run -q --` (dev: small shapes,
panics incl. arithmetic overflow caught per case) and `cargo run
-q --release --` (all shapes, `overflow-checks = true`). Its
`--dump-corpus <dir>` writes the candidates in each fuzz target's input
layout for a bounded replay (`cargo fuzz run <target> <dir> -- -runs=1`).

Two findings, both receipted in `study/adversarial-gates.md`:

- **F/L1 — lazippy sized-decode unbounded walk / allocation abort
  (blocked-fix, owner lazippy).** The unsized path carries
  `UNSIZED_OUTPUT_CAP` (lazippy#13); the SIZED path has none: `decode_sized`
  (`lazippy/src/decode/mod.rs`, `Vec::with_capacity(uncompressed_size +
  SYMBOL_ROOM)`) sizes straight off the header's declared length, and a
  20-byte crafted `.lzma` header declaring 2^32+ aborts the process with
  an uncatchable allocation failure; claims inside overcommit walk the
  padded range-coder toward the lie for minutes. Quarantined:
  `fuzz/crashes/lazippy_sized_huge_declared_length_01.bin`
  (sha256 `15a784ff…fb97`, 20 bytes). The neighborhood fuzz arena masks
  its declared sizes (`fuzz_lzma_stream` keeps claims ≤ 8 MiB), so the
  committed targets cannot reach it — reachable through the public
  `lazippy::decode`.
- **F/L2 — the same class through the umbrella's raw-LZMA folder
  (blocked-fix, owner lazippy via the umbrella decode call).** A crafted
  97-byte `.7z` (one raw-LZMA folder whose folder-metadata unpack size
  lies 2^34) aborts/alloc-crawls in `Archive::parse` →
  `reader().extract_all()`. The LZMA2 lane rejects the same lie cleanly
  ("end marker before the declared size"); the raw-LZMA lane walks.
  Quarantined:
  `fuzz/crashes/7z_lzma_folder_claimed_size_01.7z`
  (sha256 `037d769b…ea249`). Counterexample source: the sweep's
  header bit-flip battery; reproduction: decode the quarantined inputs
  through `lazippy::decode::decode` / `Archive::parse`+`extract`.

Both follow the same protocol as the 2026-12-02 row: committed artifacts
must not vanish with /tmp, receipts in the PR body + here; fixes are a
lazippy follow-up slice (same shape as lazippy#13's unsized cap).
