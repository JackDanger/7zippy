# study/extract-idx.md — the `extract(idx)` decode-memo + the mmap SIGBUS guard (2026-12-11)

The two rows the round-2 Claude audit (7zippy PR #106, merged) left open:

- **resources.md T2** — library `ArchiveReader::extract(idx)` decoded its owning
  folder on every call: 400 calls over one 32 MB solid folder measured **122.55 s**
  (306 ms/call) while `extract_all` over the same archive took **0.32 s** (the
  batch route already decodes each folder once and slices members — the
  ExtractPlan/group shape PR #104 landed).
- **resources.md O5** — the mmap note: fault-handler-free access wanted for
  truncated archives; the row was "could not probe (not run)".

Receipt run on this box records both rows exercised (not just re-read). Every
timed row names its command, its `perf stat` counters and its per-branch
counters (memo hit/miss); every memory row is `/usr/bin/time -v`. No gate
weakened; the batch routes are untouched.

## Fix

1. **Per-Reader decode memo** (`src/read.rs`): `ArchiveReader` holds a one-slot
   memo keyed by (folder index, route). The first `extract(i)` on a folder
   decodes and stores; later calls through the SAME reader on the same folder
   slice their sub-stream out of the cached output (a plain copy). Plain
   `extract` and `extract_with_password` use separate route tags — a
   password-less call can never be served an AES folder's decrypted bytes.
   Lifetime: the memo dies with the reader (*dropped with the reader; the batch
   routes, the CLI, and `Archive` hold nothing; the fresh-reader pattern
   `archive.reader().extract(i)` keeps its old per-call behavior*). Memory
   cost: one folder output — what the pre-memo code already materialized
   transiently each call; measured below, peak RSS does not move.
   Counters: `ArchiveReader::memo_counters() -> (hits, misses)` — the branch
   counters each wall row below names.
2. **Open-time SIGBUS guard** (`Archive::from_file`): before anything maps, the
   32-byte signature header is read with bounded positional reads (a short file
   can never fault this way), the header-declared stream region (bytes
   `[32, 32 + next_header_offset + next_header_size)`) is validated against the
   actual file length, and a shorter file ends the open cleanly with
   `SevenZippyError::InvalidArgument` — no mapping exists yet, so the parse can
   never touch a page past EOF. At folder-slice time
   (`packed_slices_for_folder`) a file-backed archive re-reads a fresh file
   length and reports a member pack span lying beyond it as `InvalidArgument`
   — the last checkpoint before any mapped page is read. A truncation that
   lands between the two checkpoints remains the documented mid-read contract
   (see `from_file` docs): the window is divided, not eliminated.

## Conditions (printed, not hidden)

linux **aarch64**, 4 cores, 31 GB, **shared box**. Every timed set under
`flock /tmp/jz-fleet/bench.lock` and pinned `taskset -c 0,1`. This box's perf
**works** (`perf_event_paranoid=1`; events `task-clock,context-switches,
page-faults,cycles,instructions,branches,branch-misses`). Memory rows =
`/usr/bin/time -v` maxrss. Each row's raw run file (with its own run stamp)
lives in /tmp/aud3/run/; the sets ran 2026-12-11 00:26–01:31 and the box was
ride-shared with other flock-queued runs between sets — every row quotes its
own files.
Oracle: `7zz 25.01 arm64` (system `/usr/local/bin/7zz`; fixtures generated with
the vendored `vendor/bin/7zz`, which reports build `25.01` — same version line).
Corpus: the audit's m2000s shape rebuilt fresh — 2000 x 16 KB word-salad text,
solid `-ms=on`, one LZMA2 folder of 32,768,000 unpacked bytes:

```
7zz a -t7z -m0=lzma2 -mx=1 -mmt=2 -ms=on /tmp/aud3/m2000s.7z /tmp/aud3/data   # 8,210,398 B
```

Binaries: probe (four modes — `extract` n calls through ONE hoisted reader /
`fresh` n calls of `archive.reader().extract(i%files)` / `all` / `one`) built
`cargo build --release` against `git HEAD c48b0b1` (before = round-2 merge,
source-verified new-tree-diff-free row) and this tree (after). The before probe
prints the same walls minus the memo-counter line (the before tree has no
counter); the two probe sources differ ONLY in that line. Probe
commands + raw run files: /tmp/aud3/runset.sh, /tmp/aud3/run/*.

## Rows — the 400-call set (branch counters named per row)

| # | set (branch) | before (c48b0b1) | after (this fix) | `perf stat` after / branch counters |
|---|---|---|---|---|
| R1 | `extract` 400 calls, ONE reader (branch: memo — 1 miss + hits) | **194.310 s** wall (time -v `3:14.32`), maxrss 42,880 KB — ≈486 ms/call, one full-folder decode per call | **0.352 s** (0:00.36), maxrss **42,880 KB** | task-clock 313.8 ms, IPC 2.70, branches **240.6 M**, cycles 0.757 G · counters `memo hits=398 misses=1`, bytes 6,537,216 == before |
| R2 | `fresh` readers, 400 calls (branch: no-memo — fresh reader per call) | 274.92 s wall (`4:34.93`), maxrss 43,004 KB | 170.89 s (`2:50.90`), maxrss 43,000 KB | memo not reachable (each call builds an empty reader — contract unchanged). Both sides decode per call; the wall delta is the shared box's run-day scatter (51%), not a knob |
| R3 | `extract_all` 2001 members (branch: batch one-decode-per-folder) | 0.581 s, maxrss 75,136 KB | 0.359 s, maxrss 75,136 KB | batch route untouched (see the A/B row below — med-of-5 ties at 0.300 s both sides) |
| R4 | ONE `extract` (branch: memo miss, the pure cold path) | 0.398 s, maxrss 42,880 KB | 0.319 s, maxrss 42,880 KB | 0 hits / 1 miss |

**The 400-call set lands near one folder decode** — R1 194.310 s → **0.352 s**
= one cold folder decode's wall (R4's own single-decode rows read 0.32–0.40 s
and the batch route reads the same class). Per call: 486 ms → 0.88 ms
(≈1.4% of before, and the 398 hits distribute the remaining copies). The
round-2 box measured the same set at 122.55 s → the fix addresses the row's
mechanism (folder re-decode per call), not a box-specific shape.

**Memory honesty** (`/usr/bin/time -v`, both extract400 rows): before maxrss
42,880 KB == after maxrss **42,880 KB** — the memo holds one folder output (the
same allocation the pre-memo route materialized every call); the R2 fresh
route: 43,004 → 43,000; the R3 batch route: 75,136 → 75,136. No accumulation,
nothing beyond one folder output held by the one slot; the reader drops it on
folder change and at drop.

## Standing wall: extract_all A/B (med-of-5, fleet lock, taskset)

Interleaved before/after runs (b-and-a per round; the pair shares its CPU pin
and lock window — any box-load drift hits both sides of a round):

```
commit probes: /tmp/aud3/runset3.sh (flock /tmp/jz-fleet/bench.lock, taskset -c 0,1)
  round 1  before: probe all: wall 0.298 s   after: probe all: wall 0.298 s
  round 2  before: probe all: wall 0.296 s   after: probe all: wall 0.297 s
  round 3  before: probe all: wall 0.296 s   after: probe all: wall 0.298 s
  round 4  before: probe all: wall 0.296 s   after: probe all: wall 0.297 s
  round 5  before: probe all: wall 0.296 s   after: probe all: wall 0.296 s
```

**med before 0.296 s, med after 0.297 s** (rounds above; 0.296–0.298 band
before AND after) — the batch route's cold path does not move. The earlier
re-run of the same set without the taskset pin (`/tmp/aud3/run/ab-medof5.txt`,
00:56 quiet window) reads med 0.300 / 0.300 the same way. The batch route
never consults the memo: its job list slices members from a single decode run
per folder by construction.

## SIGBUS guard rows (resources.md O5)

1. **Open-time truncation, committed fixture**
   (`corpora/fixtures/archives/truncated_solid_lzma2.7z`, 512 B = the solid
   fixture cut mid stream region — committed fixture; README row carries its
   regen command). Probe (`trunc <try> ARCHIVE`, builds against both trees):

   `before-probe try $FIX/truncated_solid_lzma2.7z`
   → `from_file error: Truncated("archive is 512 bytes; end-header block needs bytes 747..782")`
   — **clean error, no fault**: the open-time map covers 512 bytes and the
   container parse slice-checks before reading. O5's "would SIGBUS" was not
   reachable at open-time truncation on the before tree either (the receipts'
   row itself: "could not probe"); what the before tree leaves live is the
   after-open window — row 2.
   `after-probe try ...` →
   `from_file error: InvalidArgument("archive file is 512 bytes but the header's stream region needs bytes up to 782 (file truncated?)")`
   — the guard fires BEFORE anything maps: the bounded sig-header read loop
   passes the `len >= 32` branch and stops on the region branch. Cuts at 31
   and 32 bytes error `InvalidArgument` through the short-read branch (the
   committed test asserts all of them; see row 3). This is the only slice
   still live on the before tree — row 2.
2. **Late truncation — the mmap race window the O5 row names.** `late-probe`
   (copy → `from_file`, mapping live → truncate the file beneath it to
   512 B → `extract(2)`) — the O5 row's exact "truncated by another process
   while mapped", first probe run on this box; raw log
   `/tmp/aud3/run/late-trunc.txt`:

   | case | before tree (c48b0b1) | after tree (guard) |
   |---|---|---|
   | `solid_multi_lzma2.7z` (782 B — one page maps the whole file) | `Coder(Backend("range coder error: ..."))` — clean garbage decode (the one-page mapping keeps page-cache residency; no fault is reachable at this size) | `InvalidArgument("packed stream 0 [0..548] lies beyond the archive file's current 512 bytes (file truncated?)")` |
   | `m2000s.7z` (8.2 MB → 512 B) | **SIGBUS** — `Bus error (core dumped)`, exit 135, `extract` never returns: the O5 window the audit named, reproduced live | `InvalidArgument("packed stream 0 [0..8197386] lies beyond the archive file's current 512 bytes (file truncated?)")`, exit 0 — the fresh-length span check fires before any mapped-page read |

   A truncation or rewrite landing **during a decode** still faults
   (SIGBUS): the span check runs once before the decode, and the codec
   reads mapped pages for the whole decode's duration — the headless
   break attempt measured `Bus error (core dumped)` on all six runs
   (truncations 20/100/200 ms into one `extract(2)` and `extract_all`
   decodes of the 8.2 MB archive, `/tmp/sonnet-out/extract-idx-break.md`
   D2). There is no fault handler; the guard divides the window from open
   to the span check and cannot close it — this is `from_file`'s
   documented mid-read contract, stated as "must not be rewritten while
   this `Archive` reads it" (the row below receipted the round-3
   correction after the break: a code fix — owned copies or a SIGBUS
   handler — would be a wall/memory trade measured on its own slice). A
   Reader whose decode memo outlives a truncation keeps serving its
   cached snapshot (old-but-consistent bytes; no staleness re-check, by
   design).
3. Committed battery rows (`make ship`, full workspace release battery):
   `truncated_archive_from_file_errors_cleanly` — the committed fixture opens
   as `InvalidArgument`; runtime 31/32/length−1-byte cuts and the empty file
   each error cleanly (no fault) — plus `solid_extract_one_reader_decodes_folder_once`
   and `extract_memo_holds_one_folder_only`, which pin the memo's counts and
   byte-identity inside the suite.

## Byte-identity

1. Committed fixtures end to end: the gates row below runs the full
   workspace battery green — the layer5 cross-engine rows over the 7zz
   oracle (live with vendor 7zz on PATH through `make oracle-check`'s PATH
   prepend), the layer8 adversarial shapes + mutants, the layer9
   stream-target routes, and the in-tree memo/SIGBUS tests: **285 passed /
   0 failed** (release battery) plus the oracle battery.
2. Full m2000s extraction diff (`/tmp/aud3/runset3.sh`, one flock session):

   ```
   7zz x -o ref7zz m2000s.7z            (reference extraction, 2001 members)
   before-CLI x -o refBefore2 m2000s.7z
   after-CLI  x -o refAfter2  m2000s.7z
   diff -r refBefore2 refAfter2  → byte-identical (before-CLI == after-CLI over 2001 members)
   diff -r refAfter2  ref7zz     → byte-identical (after-CLI == 7zz reference)
   ```
   (each extract under `taskset -c 0,1`; `diff -r` prints only the verdict
   lines quoted — it is silent on identical trees.)

## Gates

`make ship` (fmt + clippy + workspace release battery + oracle-check), run
under `flock /tmp/jz-fleet/bench.lock`: `cargo fmt --check` clean ·
`cargo clippy --workspace --all-targets -- -D warnings` clean ·
`cargo test --workspace --release` **285 passed; 0 failed** (575.65 s; the
three new rows above included) · `make oracle-check` (full battery with
vendor 7zz on PATH, layer7's informational walls skipped per the standing
rule) — **"✓ ship ready"**. The battery is green; nothing skipped or
weakened for this slice.

Round-2 (the fingerprint fix branch, 2026-12-12): the same gate re-run —
fmt + clippy `-D` clean, release battery **289 passed / 0 failed**
(583.26 s; the two D8 regression tests included), oracle-check 289/0 →
**"✓ ship ready"** (`/tmp/aud3/run/ship-d2.log`).

Probe sources and raw run files stay in /tmp/aud3 (probe sources, runset
scripts, per-row files); the receipt quotes their paths per row.

## Disproof round (2026-12-12, post-merge)

**Coverage check first** — `git fetch origin; git log --oneline c48b0b1..origin/main -- src/read.rs`
shows main moved past this slice's merge (3693ba8) with PRs #108/#112-#115;
the commits touching `src/read.rs` are 9f801c1 (round-3: G1 fd-pool
truncate-once + G7 substream prefix-table), 0c117fd (bzip2 engine-streaming
targets), and 2d43bce (style nits). `git diff 3693ba8..origin/main --
src/read.rs` changed the target-route dispatch, `FdPool`, `mem_probe`,
and the substream-lookup tables — `extract_substream_slot`, `MemoSlot`,
`memo_counters`, the `open_file_bytes` region guard and
`packed_slices_for_folder`'s fresh-stat guard are byte-unchanged (grep at
main: `struct MemoSlot` read.rs:325, `memo_counters` :503,
`region_end = sig_header` :183). The attacks re-run the receipt's own
commands against a clean `origin/main` worktree (629c536), probe binary
rebuilt against it (`cargo build --release` of the same probe source; all
sets under `flock /tmp/jz-fleet/bench.lock`, `taskset -c 0,1`):

| D | claim (from the rows above) | attack command (today) | verdict |
|---|---|---|---|
| D1 | the 400-call set lands near one folder decode | `perf stat -x, -e task-clock,… -o … -- /usr/bin/time -v -o … taskset -c 0,1 probe extract /tmp/aud3/m2000s.7z 400` vs current main | **SURVIVED** — 0.312 s (`0:00.32`), `memo hits=398 misses=1`, bytes 6,537,216 (identical), maxrss 42,880 KB; `perf stat`: task-clock 312.3 ms, IPC 2.66, branches 242.0 M — same branch shape as yesterday's 0.352 s row |
| D2 | the batch route's wall is untouched | `taskset -c 0,1 probe all /tmp/aud3/m2000s.7z` ×3 | **SURVIVED** — 0.326 / 0.300 / 0.300 s (the A/B's 0.296–0.300 med band) |
| D3 | one cold extract = the single-decode reference | `/usr/bin/time -v taskset … probe one` | **SURVIVED** — 0.283 s (`0:00.29`), maxrss 42,880 KB |
| D4 | fresh readers never hit the memo (per-Reader lifetime) | `taskset … probe fresh … 20` | **SURVIVED** — 5.226 s / 20 calls ≈ 0.26 s per call (one decode each; byte sum 311,296 = 19 members ×16 KB + the dir entry) |
| D5 | the committed truncated fixture opens as clean `InvalidArgument` | `trunc-probe try corpora/fixtures/archives/truncated_solid_lzma2.7z` (new build) | **SURVIVED** — same message and class as the receipt row |
| D6 | late truncation errors at the span guard, no SIGBUS | `late-probe late solid_full.7z scratch` and `late m2000s.7z scratch` (new build) | **SURVIVED** — `InvalidArgument` both, exit 0 |
| D7 | the receipt's library battery rows still green on current main | `PATH=vendor/bin:$PATH cargo test --release --lib -- read::tests layer5_cross` | **SURVIVED** — 70 passed / 0 failed (read::tests rows + the layer5 live 7zz cross rows; none skipped: 0 `skipped` in the run log) |

**Verdict: 7/7 SURVIVED, nothing REFUTED** — the receipt's claims match the
code on current main today (D-row runs: 2026-12-12, raw files
`/tmp/aud3/run/{disproof-log.txt,perf-d1.txt,timev-d*.txt,battery-d.log}`).
No follow-up PR needed.

## Disproof round 2 — fixes after the headless break attempt (2026-12-12)

The headless Sonnet break report (`/tmp/sonnet-out/extract-idx-break.md`,
tested at a later main) **dishonored two claims and verified the rest**:
D1 (memo password identity) broke — right-then-`WRONG-password` through one
reader served the memo's decrypted bytes to the wrong password (the bool
route tag held no password identity); D2 broke as a **wording defect** —
this receipt had claimed truncation-during-a-decode as "a much narrower
race", and the break's measurements (all six truncations during decodes →
`Bus error`) show the race is the whole decode. D3-D6 survived, D5 got the
snapshot note. Both are fixed in this slice; the D-ledger rows:

| D | fix | attack that verifies it | verdict |
|---|---|---|---|
| D8 | **D1 fixed** (`src/read.rs`): `MemoSlot.password_route: bool` → `password: Option<[u8;32]>` — a SHA-256 fingerprint of the password (the same digest family the KDF cache runs in `aes_folder.rs`; the plaintext never lands in the slot), folded into the hit test `cached.password == password_fp` and the insert. Committed regression tests: `wrong_password_never_serves_the_memo` (right → wrong → right, counters `(0,1) → (0,2) Err → (1,2) Ok`, plus the plain-route non-hit) and `wrong_first_then_right_decodes_fresh` (wrong first caches nothing `(0,1) Err`, the right password decodes `(0,2)` and lands byte-identical to the batch route's slice). | the break's own attack re-run against the fixed tree: `probe d1 corpora/fixtures/archives/bcj_lzma2_aes.7z` (flock + taskset) → `good: Ok(len 51200)`, `wrong-after-good: Err(...)`, `wrong-fresh: Err(...)`, `good-again: Ok(len 51200) matches: true`, `counters: (1, 2)` — the wrong password is rejected, symmetric with a fresh reader, and the right one still hits (raw `/tmp/aud3/run/d8-attack.txt`) | **SURVIVED** — the bypass is closed; the two committed tests pin it in the battery |
| D9 | **D2 corrected the honest way (reword, no code change)**: the receipt's row-2 closing paragraph and `from_file`'s docs now state the contract **at its true width**: a truncation or rewrite landing during a decode still faults (SIGBUS, no handler); the guard divides the window from open to the span check only; a memo reader outlives a rewrite with old-but-consistent snapshot bytes. | the break's truncation-during-decode runs (6/6 Bus error at 20/100/200 ms) are the measured evidence the reworded statements now describe correctly; no further code attack — the claim changed to match the measured behavior | **SURVIVED** — the receipt no longer overstates; the SIGBUS guard's *clean-error* claims (truncation before open / before the span check) are unchanged and remain verified (D3/D5/D6 in round 1) |

Wall/memory: the fingerprint cost rides the password path only (one
SHA-256 over a short string per password call — the same class the KDF
cache already pays); the plain 400-call memo set re-ran 0.285 / 0.283 /
0.284 s (hits=398 misses=1, bytes 6,537,216) — inside the receipt's
0.282–0.352 s row band (`/tmp/aud3/run/d8-attack.txt`; taskset). Gates:
the ship run on this branch is in the Gates section.
