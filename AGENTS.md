---
project: 7zippy
status: in-progress
status_description: "Encode campaign slices 1-2 landed (lazippy#39 f1da0d0 + #40 54775bc5): priced-tier per-segment attribution with instrument artifacts corrected — walker at cross-engine parity (no lever), corrected walls mixed 2.49x / text 1.18x / fp 1.28x, remaining segments P2a price-table maintenance 14.9/20.3% vs C ~2% + mixed init amortization 23.5 ns/B (probes H4/H5, jz-enc3 running). Completion-disproof protocol standing across the fleet (CLAUDE.md 2026-12-12); extract-idx disproof 7/7 on post-merge main. Wrong-password CRC gates landed through round 7 (re-break #2-#5 Q/S/T/F-rows): #124's verify_substream_crcs (sub-stream digests at decode-complete) + folder.unpack_crc verified (Q8), the CLI direct-copy plan gated via streamed CRC folds (Q7), spec digest-count parsing fixed so folder-CRC'd singles skip SubStreams digests (Q9), Q3 decided by 7zz reference (copy plan per-member, memo surfaces strict whole-fill) Q10 re-measured flat, then round-5 (D19-D22): the three fragment-streaming branches gained per-member streamed CRC folds (no whole-output holds, 48 MB maxrss flat), SubStreams digest parsing translates folder CRCs per the spec into slot digests, multi-stream folder-kCRC and no-SubStreams shapes follow 7zz's measured accept-behavior, zero-length members land on disk, and round-6 goes per-member on `extract(idx)` (refuses exactly the corrupt member, hits re-verify their slice receipted with the wall in band) with failing-`x` disk-shape parity at the CLI and the per-member bounded decode calling into the sibling lazippier decode (the walk's chunk target clamps at the caller's bound — the lazippier PR rides the 7zippy PR; D14-D29 in study/extract-idx.md; fixtures r5_*/r6_* committed as our own). Round 8 landed (PR #137, rides xzippy#26): the t-route finalizes delivered folds on decoder errors (W7), the failing-x writes them byte-identical to 7zz (W2/W3; D33 closed), the wording order mirrors 7zz's L_tail (W4); battery 314->319 with the r7_* craft rows. Round 9 in flight (PR fix/jz-idx-round9): the decoder's own tail strictness — over-read marker + the reference stream-end rule (B3), B1/B2 delivered-prefix parity byte-identical to 7zz both builds, the `-f IDX` per-member CLI probe, the three fusion rows; battery 319->327."
last_updated: 2026-12-12
last_updated_by:
  - human:termag
wiki_schema_version: 1
---

# AGENTS.md — 7zippy

## What This Is

7zippy is a pure-Rust implementation of the 7z archive format: a Rust CLI and
library (`a`/`x`/`e`/`l`/`t`) over an umbrella of algorithm-specific sibling
crates (`lazippy` LZMA, `xzippy` LZMA2/.xz, `bzippy2`, `pippyzippy` PPMd,
`jumpzippy` BCJ filters, `deltazippy`, `aeszippy`/`lockzippy` AES, …).
The goal is the bar gzippy cleared for gzip: world-class on every axis
(compression ratio + speed, decode speed, format coverage, thread scaling,
CPU architecture), measured against the `7zz` oracle on a frozen census
corpus (silesia + jackdanger's squishy).

## Status

- Phase 1 (2026-05): every codec row Decode=✅ Encode=✅ Oracle=✅, via
  wrapper crates around existing Rust backends (lzma-rust2, flate2/gzippy,
  bz2, …). Live matrix: `STATUS.md`.
- Phase 2 (now): native rewrites replacing the wrappers, starting with
  lazippy's own LZMA range coder; the census/bench loop
  (`scripts/census/`) drives which improvements land next.
- The CLI is real (`a` `x` `e` `l` `t`); chained filter folders decode
  through the generic bond-graph path; every archive we write parses in
  `7zz` (and vice versa) per the oracle tests.

## Repository Layout

```
7zippy/
├── src/container/            7z header/folder/coder byte-level parsing
├── src/pipeline/             coder dispatch; one module per codec wrapper
├── src/cli.rs                the 7zippy binary (drives the library paths)
├── src/tests/                layer0..7 tests + oracle harness (7zz shelling)
├── benches/                  criterion benches (fixtures, not the census)
├── fuzz/                     libFuzzer harness; self-owned workspace, nightly
│                             targets: fuzz_parse* over the lib API,
│                             fuzz_lzma2_chunks / fuzz_lzma_stream over the
│                             sibling decode APIs, fuzz_codec_streams over the
│                             ppmd/bzip2/deflate(gzip) surfaces,
│                             fuzz_decode_chain over the
├── corpora/                  corpus fetcher + pinned fixtures; squishy shas
│                             pinned in corpora/squishy/MANIFEST.json
├── scripts/
│   ├── census/run.sh         frozen 7zippy-vs-7zz census over the corpora
│   ├── census/report.py      census JSONL -> markdown receipt
│   ├── checkout_siblings.sh  clones the sibling crates to ../
│   └── install_7zz.sh        7zz installer (sudo apt or local vendor/bin)
├── docs/board/sprint-*/      census receipts and sprint records
├── STATUS.md                 codec matrix — source of truth for position
└── CLAUDE.md                 dev rules (oracle non-negotiable, STATUS in
                              every src/ commit, one production path)
```

Sibling crates live at `../lazippy`, `../lazippier` (a clone of the renamed
`xzippy`), `../bzippy2`, etc. — created by `scripts/checkout_siblings.sh`.
Each has its own `STATUS.md` for piece-level state.

## Architecture

```
CLI / library API (src/cli.rs, src/read.rs, src/write.rs)
        │
Container parser (src/container/): signature header, end header, folders,
coder IDs, uint64 props, CRCs.
        │
Pipeline dispatch (src/pipeline/): method-ID -> Box<dyn Coder>
   single-coder folders     -> one coder
   chained folders          -> generic bond-graph decode (decode_chain)
   AES folders / BCJ2 4-stream folders -> dedicated paths
        │
Codec sub-crates: lazippy (LZMA), xzippy (LZMA2), bzippy2, pippyzippy,
jumpzippy filters, deltazippy, gzippy 1.1 (deflate/deflate64 + declared-size decode), aes
```

**Trade-off:** the archive writer emits one folder per file (Phase-1 shape)
— simple, single-pass, byte-exact for the oracle / gives up solid archives
and multi-stream packing for now; the reader handles both shapes (solid
bundles route through SubStreamsInfo sub-stream bookkeeping, one folder per
file through the legacy 1:1 path).

## Build, Run, Verify

```bash
cargo build --release                    # binary at target/release/7zippy
cargo test --workspace                   # fast suite
make oracle-check                        # 7zz round-trips (vendor/bin/7zz)
# fuzz harness (separate workspace; never built by the root):
cd fuzz && RUSTUP_TOOLCHAIN=nightly cargo fuzz run fuzz_parse -- -max_total_time=120
# (nightly override because rust-toolchain.toml pins stable; ASAN_OPTIONS=
#  detect_leaks=0 silences container leak noise)
make corpora                             # silesia + enwik8 + calgary + squishy
CENSUS_THREADS=4 scripts/census/run.sh   # ~10 min -> /tmp/7zippy-census
python3 scripts/census/report.py /tmp/7zippy-census/census.jsonl
make                                     # fmt + clippy + tests: local CI
```

Direct commits to main are allowed (policy 2026-11-30); batch remote
pushes — the GitHub ruleset still requires a PR per push, so local main
accumulates commits and pushes ride quick auto-merge PRs at slice
boundaries.

## Overlapping work

On a termag box, read the `termag-overlap` skill (`~/.claude/skills/termag-overlap/SKILL.md`) when you
start planning a task and before you open a PR. It lists open PRs and recent commits on the default
branch that touch the same files, flags or names, so you can tell the user before building something twice.

## Sharing files

On a termag box, read the `termag-spaces` skill (`~/.claude/skills/termag-spaces/SKILL.md`) before sharing
a file with a person, saving a plan that should outlive the session, handing files to another agent or box, or saving what you make (Project files, or My files).

## Previewing changes

On a termag box, read the `termag-local-preview` skill (`~/.claude/skills/termag-local-preview/SKILL.md`) when
someone asks how to preview their changes, or says termag's Browser tab looks pixelated. It gives them the
`termag gonfalon-attach` or `termag forward` command that opens this box's app in their own browser.

## Gotchas

1. **Sibling crates drift** — upstream renamed lazippier→xzippy,
   jumpzippier→bcjzippy, lockzippy→aeszippy (GitHub redirects keep old URLs
   alive). 7zippy's Cargo.toml aliases package `xzippy` as `lazippier` so
   call sites stay stable.
2. **7zz inserts filter chains by default at -mx≥5** — plain `7zz a`
   archives often contain two-coder folders (BCJ/Delta before LZMA2). Any
   new format feature must keep the generic bond-graph decoder honest.
3. **mattmahoney.net flakiness** — calgary.tar and textdata.html 404 as of
   2026-11-30; enwik8.zip's served bytes no longer match its long-published
   sha. Census corpus = silesia + squishy; enwik8 stays out until resolved.
4. **7zz option syntax** — official 7-Zip 25.x needs attached values
   (`-oDIR`, `-md=1m`); the vendor binary and CI's apt binary behave the
   same, so census commands port between boxes.
5. **Oracle tests are gated on 7zz at runtime, not by name filters** — the
   live cross-engine rows in `src/tests/layer5_cross.rs` call `require_7zz!()`,
   which silently skips when `7zz` is not on PATH (bare dev machines), and run
   for real otherwise. `make oracle-check` now runs the whole workspace
   battery with the vendor binary guaranteed on PATH (`--skip layer7` keeps
   the informational layer7_perf wall-bounds out). The old name-filter form
   (`cargo test -- --include-ignored oracle`) matched only 5 BCJ round-trips
   + 4 spec-string unit tests — do not go back to name-filter scoping.

## Delegating work

On a termag box, `termag ask <box>/<project>` runs a headless Claude Code turn on a clone
of one of your own projects' pushed code, with your access, network and tools on its box (no
sandbox), and hands back its reply and a draft PR. Run it on a new box
(`termag project create … --new-box --from …`) unless the ask is small and mostly reads
code; a `--thread` follow-up goes to the box and project its thread started on. Read the
`agent-ask` skill (`~/.claude/skills/agent-ask/SKILL.md`) before spinning up a subagent or
delegating work.

## Related

**Other projects:**
- `gzippy` — the finished gzip sibling; the process template (censuses, receipts, one-encode rule) this project follows.
- `xzippy` (formerly lazippier) — boxed as the LZMA2 side of the family.

**Topics:**
- _none yet_

<!-- agent-wiki:backlinks-start -->
_No incoming links yet._
<!-- agent-wiki:backlinks-end -->
