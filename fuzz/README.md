# Fuzz harness — container parser

libFuzzer targets over `sevenzippy`'s public library API. Three targets, one
surface each:

| target | calls | gate |
|---|---|---|
| `fuzz_parse` | `Archive::parse(bytes)` | parse must never panic — garbage returns a clean `Err` |
| `fuzz_parse_extract` | `Archive::parse` → `reader().extract_all()` | decode every parsable archive; extraction errors stay wrapped, only panics count |
| `fuzz_parse_extract_solid` | `Archive::parse` → `header().main_streams` (+ `num_total_unpack_streams >= 2` gate) → `file_substream_slots()` → `extract_all` | drives the PR #46 sub-stream bookkeeping (multi-folder / solid folders); single-stream archives return early |

Errors are never unwrapped: `Ok`/`Err` both return. A panic, hang, OOM, or
sanitizer abort is the finding.

## Run

```bash
cargo fuzz run fuzz_parse             -- -max_total_time=120
cargo fuzz run fuzz_parse_extract     -- -max_total_time=120
cargo fuzz run fuzz_parse_extract_solid -- -max_total_time=120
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
  (signature-only/leading-garbage shapes). Run-grown units are discarded
  before committing — the committed seeds are the reproducible floor.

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
  repo's slice, tracked as a HIGH PRIORITY follow-up.

## Post-fix re-run (2026-12-02)

The lc=0 class found in the first session was fixed on xzippy's side by
`fix(decode)` (xzippy#13, merged): the literal sub-coder index no longer
shifts by 8 for the legal lc=0 props. Re-run with lazippier at that main:

- `fuzz_parse`: clean.
- `fuzz_parse_extract`: 620,349 runs in 121 s, clean.
- `fuzz_parse_extract_solid`: 1,025,376 runs in 121 s, clean.

The quarantined inputs in `fuzz/crashes/` all pass single-input runs
against the fixed build; they stay committed as regression gates.
