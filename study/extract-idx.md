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

## Disproof round 3 — the sonnet re-break's Copy+AES adjacent finding (2026-12-12)

The re-break report (`/tmp/sonnet-out/extract-idx-rebreak.md`, its closing
"Adjacent finding, not a break of any claim") named one live gap outside the
D-rows: on a Copy+7zAES archive `extract_with_password(WRONG)` returns `Ok`
with garbage (200,000 B on their fixture) because no CRC check runs on that
route — the archive layer's CRC lived behind the `t` route's digest path —
and only the LZMA2 inner's own decoder error rejects wrong-password garbage
(the Copy inner accepts anything). 7zz refuses the same shape honestly:
`7zz t -pWRONG copy_aes.7z` → `ERROR: CRC Failed in encrypted file. Wrong
password?`, rc=2. This round lands the decode-complete CRC gate.

**Fix** (`src/read.rs` + a `SevenZippyError::Crc` class): `verify_substream_crcs`
hashes every sub-stream of a decoded folder that the header carries a CRC
for and compares it against the SubStreamsInfo CRC. The gate rides every
route that materializes the folder output whole — the per-member fill
(`extract`/`extract_with_password`), the batch collect route's `run_job`,
the block-schedule collect route's assembly, and the target routes'
whole-folder arm (CLI `x`/`e`/`t`) — so wrong-password garbage fails the
extract with 7zz's wording class (`CRC failed: sub-stream {slot} of folder
{folder} (encrypted file): header {expected:08x}, decoded
{observed:08x}. Wrong password?) instead of passing as `Ok`. On the memo
route the gate runs at FILL time, immediately after the decode and before
the slot is stored: a CRC-mismatching decode errors out and caches nothing
(so a wrong password can neither fill the memo nor reach a caller), and a
memo_HIT serves that fully-verified fill **without re-hashing anything**
(the extracted bytes were verified at their fill; the 400-call wall row
D12 below shows the band held — no hit-path re-hash exists to time). The
Copy-identity fast path and the fragment-streaming target branches keep the
memory-axis shape (nothing there holds the folder output whole); their
on-disk CRC parity already rides the `t` route's Digest targets, and a
counted streamed-CRC x-route follow-up row is receipted, not snuck in.

Fixture: `corpora/fixtures/archives/copy_aes_200k.7z` — 7zz-built
(`7zz a -t7z -m0=copy -ms=off -mmt=1 -p"copy-gate-2026" copy_aes_200k.7z
copy_aes_payload.bin`; payload = the deterministic `(i*31+17) % 251`
arithmetic pattern × 200,000, byte-exact across regens; sub-stream CRC
`7FCF95D7`; fixture sha256 `76a0b13e…`; the README carries the row).
Reference behavior on it: `7zz t -pWRONG` → `ERROR: CRC Failed in encrypted
file. Wrong password? : copy_aes_payload.bin` (rc=2); with the right
password rc=0.

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D10 | a wrong password can no longer pass as `Ok` on the per-member route family (the plain and the AES call surface), and the right password is untouched | `fix-probe crc copy_aes_200k.7z copy-gate-2026 WRONG-password` — the same command against the **before** build (main 5a914bc probe `/tmp/aud3/run/crc-gate/fix-probe-before`) and the fixed build (`fix-probe-after`), plus the 7zz reference above | **SURVIVED** — before: `good: Ok(len 200000, fnv 1a90ffe747c89d82)`, `wrong-after-good: Ok(len 200000, fnv 8ee535ad2457954c)` (garbage ≠ right bytes, `Ok` — the finding reproduced live), `wrong-fresh: Ok(...)` identical, `counters: (0, 3)` (not memo-served); after: `wrong-after-good: Err(CRC failed: sub-stream 0 of folder 0 (encrypted file): header 7fcf95d7, decoded 209f8fe3. Wrong password?)`, `wrong-fresh: Err(...)`, `good-again: Ok(len 200000), matches: true`, `counters: (1, 2)` (the wrong calls are plain misses; the right fingerprint hits). Our CLI mirrors it: `t`/`x -pWRONG` → rc=1 `7zippy: CRC failed: sub-stream 0 ... Wrong password?`; right password rc=0, and `x`-extracted bytes sha256 == the payload's own (`86be7355…`) |
| D11 | the gate is route-family wide and password-hinted only where a password ran; the committed rows pin both surfaces | battery rows `copy_aes_wrong_password_rejected_at_the_crc_gate` (right→wrong counters `(0,1) → (0,2) Err → (1,2) Ok`, fresh-reader attack, plain-route `EncryptedContent` non-hit), `plain_route_corrupted_copy_rejected_at_the_crc_gate` (corrupted Copy member, plain refusal — no wrong-password hint), `copy_aes_batch_route_rejects_wrong_password` (batch surface) + the full workspace release battery | **SURVIVED** — all three new rows green, full battery green (see the Gates row below) |
| D12 | the 400-call memo wall stays in the receipt's band — the gate costs one CRC pass per FILL and the hit path re-hashes nothing | `fix-probe memo /tmp/aud3/m2000s.7z 400` ×3 per side, flock `/tmp/jz-fleet/bench.lock`, `taskset -c 0,1`; before = `fix-probe-before`, after = `fix-probe-after` | **SURVIVED** — before 0.283 / 0.284 / 0.282 s; after 0.283 / 0.283 / 0.283 s — identical to 1 ms and inside the 0.282–0.352 s row band, `memo hits=398 misses=1`, bytes 6,537,216 both sides (raw `/tmp/aud3/run/crc-gate/{ship-and-after.txt}`) |
| D13 | the gate breaks no honest decode — every fixture whose header CRC agrees with its content decodes exactly as before | the full workspace release battery, twice: the **first pass REFUTED the claim as written** — `layer8_shapes::bcj_start_offset_props_are_applied` failed with `Crc("sub-stream 0 of folder 0: header 00000000, decoded 5c3ba410")` — and reading the row found a **crafted-fixture bug, not a decode regression**: that test's hand-rolled `chain_archive` builder passed `add_encoded_file(…, 0)`, a placeholder sub-stream CRC that disagrees with the very payload the test asserts byte-exactly (the layer5 convention is the true `crc32(payload)`; a placeholder passed pre-gate only because nothing ever checked it). Fix: all three layer8 builder sites write the content-true CRC
(`chain_archive`, `bcj2_option_tail…`, `aes_kdf_cycles…`) — test purposes
and assertions untouched, no gate weakening. Fresh battery pass on the fixed
fixtures below. | **SURVIVED (after the refutation was fixed)** — battery
green on the fixed tree, the exact count in the Gates row below; the one
refutation row became a fixture fix in this same PR |

Gates: `make ship` on the slice branch — `cargo fmt --check` clean ·
`cargo clippy --workspace --all-targets -- -D warnings` clean ·
workspace release battery **292 passed / 0 failed** (582.72 s; the standing
289 grows by the three D11 CRC-gate rows) · `make oracle-check` with vendor
7zz on PATH — **"✓ ship ready"** (take 1 caught the `cargo fmt` formatting
pass — applied; take 2 single-handedly surfaced D13's crafted-fixture row
and failed on it; take 3 on the fixed fixtures is the green one — raw
`/tmp/aud3/run/crc-gate/{ship-and-after.txt,ship2.txt,ship3.txt}`). Lock
discipline note: every timed window above sat under the standing
`flock /tmp/jz-fleet/bench.lock` + `taskset -c 0,1` + med-of-3; the
holder-stamp rule (CLAUDE.md, landed on main mid-slice with #123) postdates
these windows — the receipt quotes the two live holders the wait sat behind
(the `enc9` encode lane and the audit lane) from the box's own flock queue,
not stamps.

## Disproof round 4 — the sonnet re-break #2's Q-rows (2026-12-12)

The second headless re-break (`/tmp/rb2`, scratch incl. its own crafted
fixtures — this round re-crafted everything via
`corpora/fixtures/archives/craft_round4_fixtures.py`, the shipped fixtures
are 7zz-read and the reference rows are today's own runs) found three
breaks adjacent to #124's gate; #124's rows Q1/Q2/Q4/Q5/Q6 all survived.
Everything below runs `7zz` 25.01 arm64 as the reference engine.

**Q8 break — `Folder::unpack_crc` parsed, never verified.**
`container/header.rs` reads UnpackInfo's kCRC into `folder.unpack_crc`, and
no read-side code touched it (`grep unpack_crc src/read.rs` = nothing): a
Copy folder carrying a FOLDER-level CRC only (the spec shape where
SubStreamsInfo digests are skipped for folder-CRC'd single streams)
extracted corrupted and wrong-password bytes as `Ok` on every route.
7zz refuses (`CRC Failed : <name>` / the encrypted wording). Fix: the
decode-complete gate's first check hashes the whole folder output against
`unpack_crc` when present, message in 7zz's wording class
(`CRC failed: folder {idx} output: header …, decoded …. Wrong password?`
only under a password run).

**Q7 break — the CLI direct-copy plan bypassed every gate.** `x`/`e` of a
corrupted plain-Copy member returned rc=0 with garbage files while `t` and
the library routes refused. Fix: the Copy plan folds each member's span and
the folder-wide span into incremental `crc32fast::Hasher` sinks as the
chunks stream (a `stream_span_pread` sink list; the memory-axis no-whole-
buffer shape keeps its shape), a member with a header digest is compared as
its span completes, and the folder CRC compares against the tiled fold.
Semantic alignment with 7zz measured first (see the F-rows): the bad
member's bytes LAND (they were written before the fold), the good siblings
keep extracting, and the run still fails — 7zz's
`x CRC Failed : name; rc=2; siblings on disk` is exactly the shape.

**Q9 break-fail-closed — spec digest-count rejected valid archives.** The
SubStreamsInfo kCRC reader counted one digest per sub-stream; the format
stores digests only for streams the folder does not itself cover
(7zIn.cpp's numDigests rule). The `v5two` class (folder CRC on one folder,
SubStreams digests for another) failed to parse. Fix: the reader builds the
digest-slot list per the spec rule; folder-CRC'd single streams stay
digests-None, and `cmd_test`'s per-member digest loop falls through to the
owning folder's digest for those slots.

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D14 (Q8) | a folder-CRC-only Copy archive refuses corrupted and wrong-password output with 7zz's wording class, on every route sharing the contact point | fixtures `copy_foldercrc_single.7z` (plain) + `copy_foldercrc_aes.7z` (Copy+7zAES, digest moved to the folder CRC); ours: `t`/`x -pWRONG` rc=1 `CRC failed: folder 0 output (encrypted file): header 7fcf95d7, decoded 209f8fe3. Wrong password?`; 7zz on the same bytes: `ERROR: CRC Failed in encrypted file. Wrong password? : copy_aes_payload.bin` (rc=2); pristine rounds byte-exact on both engines (the AES fixture's right-password `x` sha256 == the committed payload's) | **SURVIVED** |
| D15 (Q7) | the CLI direct-copy plan reaches the gate without holding the folder output whole; corrupted plans refuse the run while good siblings land | fixture `copy_solid_allsub.7z` + corrupted in-test (byte 32+1214): `extract_all_to_targets` → `Err(Crc("file 1 (Copy plan of folder 0): header …"))`, all three member files on disk (member 1's bytes = the refused garbage, 0 and 2 byte-exact) — x-rc 1 with 7zz's x-rc 2 + same disk shape (`x rc=2, 3 files`) on `copy_foldercrc_mixed_cA.7z`/`copy_solid_allsub_cA.7z` reference runs | **SURVIVED** |
| D16 (Q9) | spec-valid mixed digest headers parse clean | fixture `copy_foldercrc_mixed.7z`: parses and extracts per member (Q9's failing class); 7zz reads the same bytes `Everything is Ok`; the pre-fix parser rejected the same shape (the re-break's observed `Headers Error` class) | **SURVIVED** |
| D17 (Q3) | the whole-folder conservatism on the per-member/batch surfaces is a decision, not an accident — measured against 7zz per shape | mixed-corruption references (flock windows, `/tmp/rb2cross`): 7zz `t`/`x` refuse the corrupted MEMBER only (`CRC Failed : <name>`, good siblings extract; `mixed_cA` refuses folder 0's member while folder 1 stays byte-exact); ours: the CLI `x` copy plan matches that per-member shape exactly (Q7/F-row); the library memo+batch routes KEEP the whole-fill refusal because the memo's fill integrity requires it (a garbage fill must never be cached; a hit path rehash is the #124-invisible cost) — strict reading costs 0 measured walls (the fill gate is one CRC pass already counted in D12/Q10), so it stays, receipted | **SURVIVED** (alignment where the route holds no reuse; strict where the memo demands it — both states referenced to 7zz) |
| D18 (Q10) | the round-4 gates add nothing on the batch surface over #124's gate | the 48 MB plain Copy batch (`copy48m.7z`, one 48 MiB member, sub-stream digest `fee74d34`): `probe all` med-of-3, flock+taskset — pre (= main #124 `1711288`) 0.023 / 0.022 / 0.021 s, post (all round-4 gates) 0.023 / 0.022 / 0.021 s — byte-identical walls (48,000... bytes 50,331,648 both sides) (`/tmp/aud3/run/crc-gate/q10-copy48.txt`; pre probe built from a `main-wt` worktree checkout, removed after the run) | **SURVIVED** |

Committed rows: `folder_crc_only_archive_verifies_and_refuses`,
`folder_crc_mixed_parses_and_gates_per_folder`,
`copy_direct_plan_gates_corruption` (the ExtractTarget::File plan route the
CLI rides), `folder_crc_aes_wrong_password_refuses_at_the_gate` — the
battery grows 292 → 296. The corrupted fixture variants are crafted
in-test (the #124 D11 pattern: pristine fixtures committed, byte flips
in-memory), the 7zz reference verdicts above come from the corrupted
copies in `/tmp/goals/rb2cross` (rebuilt by the same craft command + a
packed-byte flip; not committed — the fixtures + expected rows are).

Gates: on this branch, `make ship` — fmt/clippy `-D` clean · release
battery **296 passed / 0 failed** (580.72–593.25 s; the standing 292 grows
by the four committed CRC rows) · oracle-check green — **"✓ ship ready"**
(take 1 caught clippy nits in the new test rows; take 2 surfaced a
battery-row reconciliation — `cli::tests::test_detects_corrupted_crc`
expected the digest loop's `Ok(FAILURE)` path, the copy-plan gate now
refuses first with the same corruption verdicts, matched to #124's
wrong-password dual-acceptance shape; take 3 on the aligned row is the
green one — raw `/tmp/aud3/run/crc-gate/{q10-ship.txt,q10-ship2.txt,q10-ship3.txt}`).
PR: #126, MERGED (CI green: docs, bench, macos / aarch64 / x86_64 ubuntu,
test); this row's numbers ride that merge.

## Disproof round 5 — the sonnet re-break #3's S-rows (2026-12-12)

The third headless re-break (`/tmp/sonnet-out/round4-rebreak.md`) zeroed in
on the streamed routes #126's follow-up row had named and measured the
folder-CRC scope against the oracle. All S-rows re-referenced here with
today's own runs (7zz 25.01 arm64; the re-break's scratch was `/tmp/s3*`,
all fixtures re-crafted under `/tmp/goals/r5` this round).

**S5/S6 — the fragment-streaming branch gate.**
`write_lzma2_fragments` / `write_aes_lzma2_pair_fragments` /
`write_bzip2_fragments` stream to targets — CLI `x`/`e` of a corrupted
solid LZMA2 (or the bare-pair AES+LZMA2) member ended rc=0 with garbage
while `t` and the library routes refused; 7zz refuses the identical files
per member (`CRC Failed : m0.bin` plain / `CRC Failed in encrypted file.
Wrong password? : m0.bin` pair). Fix: the #126 copy-plan folding pattern
extended to the three branches — [`MemberCrcFolds`] holds one 32-byte
incremental `crc32fast::Hasher` per digest-carrying member, every fragment
feeds the member-intersecting spans, and the first mismatch fails the run
after the stream (fragments already landed — 7zz's disk shape). No whole
output held: the 48 MB pre/post `/usr/bin/time -v` rows below read flat.

**S7 — the `t` route's folder-CRC fall-through false-failed valid
archives.** The `cli.rs` digest loop applied `Folder::unpack_crc` to every
digest-less member, so `r1`/`r3`-class archives (multi-stream, folder
kCRC + partial digests) printed `CRC FAILED` on `t` while `x` and the
library accepted. Fixed in the parser instead: `header.rs`
`parse_sub_streams_info` now translates the folder CRC into its slot's
digest exactly where the spec's digest-count rule says it stands in (one
sub-stream + SubStreamsInfo present, no stored digest) — the fall-through
is deleted, and every route reads `unpack_stream_crcs` the same way.

**S8 — stricter-than-7zz folder-kCRC checks.** The measured 7zz rule
(taken from this round's own reference rows below): the folder kCRC is
consulted ONLY for a single-stream folder that has a SubStreamsInfo block
carrying no stored digest for the slot; multi-stream folder kCRCs
(r2c/r3d) and SubStreams-less headers (nsbad) are decorative. The
unconditional `unpack_crc` check at the top of `verify_substream_crcs`
and the copy plan's folder-wide fold are removed; `aesfcbad`-class
headers stop carrying a misleading `Wrong password?` because their folder
CRC no longer gates (valid digests cover the slots). One measured
deviation row remains below (D21's accept-on-alignment rows are the point
of the round).

**Side — the zero-length member.** `stream_span_pread` skipped `write_at`
for `len == 0`, so a solid Copy folder whose middle member is empty
printed `+ m5.bin` without creating the file; 7zz creates it. The empty
span writes once now.

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D19 (S5/S6) | the three fragment routes gate per member with 7zz's wording class, no whole-output holds | fixtures `r5_lzma2_solid.7z` / `r5_aes_solid.7z` / `r5_bz2_solid.7z` (7zz-built, seeded-random payloads): in-test flips (`32+2000`) — plain: `Err(Crc("file 0 (streamed decode of folder 0): header 1e1a11ab, written 6946a901"))` with the refused bytes + good siblings on disk; pair: the same class + `. Wrong password?` (7zz hints identically on corrupted-under-correct-password data, measured `ERROR: CRC Failed in encrypted file. Wrong password? : m0.bin`); bzip2 refuses via the engine's own block CRCs (7zz `CRC Failed : b0.bin`/`b1.bin`) — never `Ok`. Pristine runs byte-identical to the batch route's slices. Memory: 48 MB solid LZMA2+AES `x` maxrss pre (round-5-pre tree) **149,760 KB** == post **149,760 KB**; plain 100,480 → 100,608 (+0.1%); Copy-48 keeps its 3328 KB streamed shape — nothing whole held | **SURVIVED** |
| D20 (S7) | spec-valid partial-digest archives test clean on `t` and all routes agree | fixture `r5_multi_foldercrc.7z` (3-stream solid, folder kCRC, digests for streams 0/2): `t` → `Everything is Ok (3 file(s))` rc=0 (was `CRC FAILED: r5_m1.bin` + 1 of 3), library extract per member byte-exact, corrupt-m0 still gates (`sub-stream 0 ...`) while corrupt-m1 accepts exactly like 7zz (both engines: untouched-M1 accepted, corrupted-M0 refused) | **SURVIVED** |
| D21 (S8) | ours refuses exactly what 7zz refuses on every crafted class | measured reference rows, today, on the fixtures: `r5_multi_badkcrc` (r2c, contradictory folder kCRC) — 7zz `Everything is Ok`, ours extracts all members; `r5_nsbad` corrupt — 7zz `Everything is Ok` (accepts corrupted data), ours extracts different bytes `Ok`; `r5_multi_kcrc_only` corrupt (r3d) — 7zz `Everything is Ok` (accepts garbage), ours `Ok`; the raw `Folder::unpack_crc` never gates any route directly any more — the parser translated it into the spec-valid slots only | **SURVIVED** |
| D22 (side) | a zero-length member's destination exists on disk | fixture `r5_zero_len.7z` (folder-CRC'd singles around an empty member): `extract_all_to_targets` → `m2.bin` exists, 0 bytes (`r5_zero_length_member_lands_on_disk`); 7zz likewise creates it | **SURVIVED** |

Committed rows (battery grows 296 → 306): `r5_multi_partial_digests_parse_
and_extract`, `r5_multi_bad_folder_kcrc_ignored_like_7zz`,
`r5_nsbad_no_substreams_block_accepts_per_7zz`,
`r5_multi_kcrc_only_corruption_accepted_per_7zz`,
`r5_lzma2_solid_fragment_gate_refuses_corruption`,
`r5_aes_lzma2_solid_fragment_gate_refuses_corruption`,
`r5_bz2_solid_streamed_route_never_accepts_corruption`,
`r5_lzma2_solid_fragmment_gates_hold_on_the_collect_route`,
`r5_zero_length_member_lands_on_disk`, plus the CLI `t` row
`test_r5_multi_partial_digests_tests_clean`. The accept-rows (D21) are
measured 7zz parities, receipted as THE alignment decision: our refusal
surface equals 7zz's, including its acceptance of corrupted headers that
carry no verifiable digest.

## Disproof round 6 — the re-break #4's T-rows (2026-12-12)

The fourth headless re-break (`/tmp/sonnet-out/round5-rebreak.md`, its
attack scratch `/tmp/t4` — this round re-crafted what it adopted into the
committed fixtures) attacked `MemberCrcFolds` itself; T1-T7/T11 survived
(their rows live in the report). T8, T9 and T10's claim-text row broke.
Everything below runs 7zz 25.01 arm64 as the oracle.

**T8 — `extract(idx)` whole-folder gate over-refused intact siblings.**
`verify_substream_crcs` covered the whole folder output before slicing, so
one corrupt member made every `extract(i)` of the folder error (their
p1_c1203 errs [0,1,2]). Fix: `extract_substream_slot` is per-member gated
— the CALL's own sub-stream slice is hashed against ITS digest before
hand-back, on a miss (before the memo fill — a corrupt fill still caches
nothing) and, receipted as an exception to #124's no-re-hash shape, on a
memo hit each served slice re-hashes itself. The batch/collect surfaces
KEEP the whole-fold gate at their fill (they materialize the folder once;
library run-level refusal is the receipted shape — partial output is a
CLI property, not a library one). Wall row: the 400-call memo set
(`probe extract /tmp/aud3/m2000s.7z 400`, flock + taskset, med-of-3,
re-crafted same-class fixture — the original m2000s scratch was lost,
re-crafted this round: 2006 members solid LZMA2 over the same data dir)
reads pre 0.341/0.340/0.340 s → post 0.342/0.341/0.339 s — inside the
standing 0.282–0.352 s band, the hit-path re-hash unmeasurable.

**T9 — failing-run disk shape on `x`.** `cmd_extract` returned early on a
decode failure, skipping the empty/directory entry loop and, on the
whole-folder target arm, the bad member's file. Fixed both ends: the CLI
holds the decode error, runs the entry loop to materialize directories +
empty-stream entries, reports after (rc=1 with the error text — the verb
text and exit code differ from 7zz's 2, our own standing convention); and
`run_whole_plan_to_targets` writes the members FIRST then gates
(write-then-report — 7zz's failing `x` leaves every member's file,
bad-garbage included, on disk). The class-level measured row: corrupt
`r6_copyaes_empty.7z` (Copy+7zAES pair + an empty member) — 7zz `x`:
`f0.bin mid.bin f1.bin` rc=2; ours post-fix: the identical file set, rc=1
(the pre-fix run shipped none of them).

**T10 — the Wrong-password hint stays (receipt-text amendment only).**
The hint on corrupted-under-CORRECT-password data matches 7zz's own
wording — our cross-row on `r5_aes_solid.7z`'s in-test flip (correct
`r5-pw`): ours `file 0 (streamed decode of folder 0, encrypted file):
header 1e1a11ab, written 66335154. Wrong password?` vs 7zz `ERROR: CRC
Failed in encrypted file. Wrong password? : m0.bin` — the same class
7zz prints for the identical bytes, so the C-claim's literal "hint only
under wrong passwords" text was wrong, not the behavior. The receipt's
D19 row is amended by THIS paragraph: the hint wording rides any
password-run refusal, 7zz-matched.

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D23 (T8) | extract(idx) refuses exactly the corrupt member; intact siblings — digest-carrying and digest-less — extract byte-exact, memo hits re-verified in-band | fixture `r6_p1.7z` (3-stream solid, digests 0..1 only): in-test flip inside m0 → `extract(0) = Crc(sub-stream 0 ...)`, `extract(1) = byte-exact B`, `extract(2) = byte-exact C`, `extract(1)` again = hit + re-verify pass; 7zz `x` on the same corrupt bytes rc=2 with r6_m1 byte-exact on disk. Wall: pre 0.341/0.340/0.340 → post 0.342/0.341/0.339 (band 0.282–0.352) (`/tmp/aud3/run/crc-gate/r6-wall-{pre,post}.txt`) | **SURVIVED** |
| D24 (T9) | failing `x` runs materialize dirs + empties + the bad member, then exit nonzero | corrupt `r6_copyaes_empty.7z` (7zz `-m0=copy -ppw` over f0 6000 B + EMPTY mid + f1 5000 B): ours post-fix `f0.bin mid.bin f1.bin` rc=1 (pre-fix: none of them); 7zz `f0.bin mid.bin f1.bin` rc=2 — file-set class matches (rc 1-vs-2 + "Extracted"/STDERR verb text = our standing convention, noted) | **SURVIVED** |
| D25 (T10) | the hint wording is 7zz-matched; the CLAIM text amended, no code change | the D19 cross-row quoted above (ours vs 7zz on the same corrupted-under-correct-password bytes) + this round's D23/D24 rows — the round-4receipt's C-F wording is amended by this round's paragraphs: the hint rides password runs, matching 7zz's class | **SURVIVED** (receipt-text amendment) |

Committed rows (battery 306 → 308): `extract_refuses_only_the_corrupt_
member` (read.rs) and `x_failing_run_materializes_the_full_file_set`
(cli.rs). Committed fixtures: `r6_p1.7z` (craft_round6_fixtures.py) and
`r6_copyaes_empty.7z` (7zz `-m0=copy -ppw` + an empty member; the
failing-run class).

## Disproof round 7 — the sonnet re-break #5's F-rows (2026-12-12)

The fifth headless re-break (`/tmp/sonnet-out/round6-rebreak.md`, scratch
`/tmp/f5`) attacked the round-6 headed extract idx: rows F2/F4/F6/F7
survive; F1 (two ways), F3/F8 (decoder class), F5 (plain folders get the
hint; LZMA2+AES decoder errors lose it) and F9 (the CLI's stdout claims
files it did not write) break. Re-crafted classes land as this round's
rows (`/tmp/f5/w/U_late.7z`'s mechanism adopted via our own commands).

**F1(b) — the bounded per-member decode.** The sharper break: a solid
LZMA2 folder whose LATER member's region is corrupted refused the intact
members — `decode_folder_route` decoded the WHOLE folder before any per-
member slicing, and the range-coder damage poisons the full-length walk
(their U_late: extract(2..4) all err while 7zz pulls f0 clean). Fix
(with the sibling lazippier decode change this PR carries): the walk's
per-chunk target clamps at the caller's declared output size — a chunk
whose natural end runs past the bound is cut short there, skipping the
range-coder damage of the corrupt siblings (the consumed-sync check and
the trailing-marker check skip that one chunk accordingly; whole-decode
calls keep the exact old semantics — the declared size is the whole
stream). `extract_substream_slot` now falls through to a bounded
per-member decode when the whole decode fails on LZMA2 shapes with a
member span ending inside the folder's output (the AES bare pair
decrypts whole then bounds the LZMA2 stage on the decrypted stream).

**F3/F8 — failing-`x` disk parity on decoder-class failures.** The CLI's
failed decode reported and skipped — instead it RESCUES every member the
bounded per-member path survives: the run holds the decode error, the
entry loop sweeps the stream-carrying members with per-member extracts,
writes those whose own digest passes, and reports the first (file-order)
refusal with the 7zz wording class (`Data Error in encrypted file.
Wrong password?` on real AES folders — remapped from the streamed route's
Coder errors; a plain folder's routes stay hint-free).

**F5 — the hint keyed on the folder's OWN coder.** All the hint sites
(`verify_one_substream_crc`, `verify_substream_crcs`' derive gate, the
streamed fold's `finish`) read `pipeline::aes_folder::has_aes_coder
(folder)` — a plain folder under `-p` stays hint-free (7zz's `CRC
Failed : m1`); the LZMA2+AES decoder-class errors carry the 7zz Data
Error wording (measured on the same corrupt bytes).

**F1(a) + F9 — the honesty fixes.** The `extract()` doc's "matching 7zz"
claim reworded: preceding-solid corruption is not checked in the
per-member framing (7zz's rc=2 reports the preceding member — receipted
as the divergence). The CLI's failing-`x` stdout stops claiming what was
not written: `+ name` prints only on decode success (the rescue loop
prints exactly what it wrote); the count line prints only on decode
success.

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D26 (F1(b)) | extract(idx) on LZMA2+AES solid classes extracts intact members when a LATER member's region is corrupted | the live per-class runs: `U_late` (plain, damage in f2's region) — extract(0)/(1) = dd+e0 (empty/dir entries), extract(2)=f0 19561 Ok, extract(3)=f1 19558 Ok, extract(4)=f2 Err (the member's own damage; 7zz `x U_late.7z f0.bin` rc=0 with sha1 `215bbb681a0e` == ours byte-identical); `L_late` (-ppw) — extract(2..4) all carry 7zz's `Data Error in encrypted file. Wrong password?` wording (7zz per-member `Data Error ... : fN.bin`) | **SURVIVED** |
| D27 (F3/F9) | the decoder-class failing-`x` writes every member the bounded path survives, reports honestly (no unfound claims), exits rc=1 | the battery row `x_failing_decoder_class_reports_and_rescues_honestly` (r5_lzma2_solid flip@2000, the m0-span decoder-class): decode err → the rescue writes m1/m2 byte-exact against the pristine members, m0's streamed file present at its own length, no `Extracted N file(s)` stdout, Err return; the F9 assert pair (stdout/file-set) | **SURVIVED** |
| D28 (F5) | the hint's scope is the folder's OWN coder; the streamed decoder errors carry the 7zz Data Error class | battery rows `wrong_password_hint_fires_only_for_aes_folders` (plain r5_multi under `-pPW` → the CRC class WITHOUT the hint; the AES pair under `-pr6pw` → the 7zz hint class) + `aes_decoding_error_carries_data_error_class` (the r5_aes chunk-header flip: ours `coder error: Data Error in encrypted file. Wrong password?` == 7zz's `ERROR: Data Error in encrypted file. Wrong password? : m0.bin` on the same bytes) | **SURVIVED** |
| D29 (F1(a)) | the doc claim honestly states the per-member framing | the round-7 doc reword (`read.rs` extract()'s "matching 7zz" paragraph: "preceding-solid corruption is not checked in per-member framing") + the F1(a) cross-row: their `d_TTF_c1`-class runs quoted (`extract(2) = OK 613 bytes` while 7zz rc=2 names m1) — the honest divergence receipted, no code change | **SURVIVED** (doc-text fix) |
| D30 (F2/F4/F6/F7) | the surviving rows stay green | the battery keep-the-lights rows: zero-length member rows (`r5_zero_length_member_*`), the round-6 extract(idx) + failing-shape rows, the memo sweep (round-5's `r5_multi_partial_digests_parse_and_extract` digest-less-m1 rows + the round-6 hit re-verify) — the full lib sweep 311/0 lands every prior fixture row | **SURVIVED** |

Committed rows (battery 308 → 314): `extract_bounded_decode_survives_
late_damage`, `wrong_password_hint_fires_only_for_aes_folders`,
`aes_decoding_error_carries_data_error_class` (read.rs) +
`x_failing_decoder_class_reports_and_rescues_honestly` (cli.rs). The
r7 battery drives the committed round-5/6 fixtures
(`craft_round7_fixtures.py` notes the pointer). The SIBLING change
(lazippier's `decode_chunk_stream` bound clamp) lands as its own PR —
the umbrella's row holds only with the sibling merge in.

**Round-7 landing verification pass (2026-12-12, the verification slice
over d701537; every run below is our own command at the landing
worktree, oracle = local `7zz` 23.01 at /usr/local/bin).** Lessons and
repro set: the re-break #5 scratch (`/tmp/f5`), rebuilt at this box's
own copies (`/tmp/f7/w/*`) — U_late/L_late = the scratch pristine
U.7z/L.7z flipped at 19004/18532 (offsets recovered by diffing their
classes against the pristine; both the original ^0x5a and our ^0xff
values land the identical classes). CRITICAL pitfall receipted here:
`/tmp/f5/tgt/release/probe` is the re-break box's 14:55 build (pre-clamp,
pre-round-7) — running the F-rows against it reproduces the whole-decode
BREAK text ("range coder error: distance 7855478 exceeds available
window (58709)") for all three U_late slots; the fresh post-land probe
(`cargo build --release` from the vendored `../lazippier` at the clamped
xzippy#25 head 72328fe) flips the rows clean. Engine-level cross: direct
`decode_7z_streaming(packed, [0x08], 19561|39119)` on the pristine U
stream errors the same way pre-clamp-style only when the packed slice is
chopped (the 19102-short cut truncates mid-chunk); the container's real
19134-byte region (6-byte chunk header + 19127 payload + the
terminating 0x00) decodes Ok at BOTH bounds with the damage present —
the clamp holds at the sibling.

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D31 (D26/F1(b) re-verified at the landing) | extract(idx) pulls intact members when a LATER member's region is corrupted, plain and LZMA2+AES; the corrupt member's own error carries the right class | own crafts `/tmp/f7/w/U_late.7z`, `L_late.7z`, `L_late_5a.7z` (flip ^0xff and their exact ^0x5a at 19004/18532; classes identical). Fresh probe: plain `U_late` extract(0)/(1)=dd/e0 Ok, extract(2)=f0 19561 Ok crc=313857f1, extract(3)=f1 19558 Ok crc=a96ca592, extract(4)=f2 Err (the member's own damage: `distance 7855478 exceeds available window (58709)` at the WHOLE-decode route; per-member bounded pulls f0/f1 clean). CRC-identity cross: `7zz x -o… U_late.7z f0.bin` rc=0 "Everything is Ok", file crc32 313857f1 == ours == pristine member digest; 7zz f1 19558; 7zz f2 rc=2 "ERROR: Data Error : f2.bin" wrote 19590 partial. AES class `L_late -pPW`: extract(2)/extract(3) Ok byte-exact (same CRCs — the bounded decrypt-then-bound path), extract(4) carries `coder error: Data Error in encrypted file. Wrong password?` (the F5 class remap at the aes boundary); 7zz's per-member x on the same bytes refuses EVERY member rc=2 `ERROR: Data Error in encrypted file. Wrong password? : f0.bin` — our encrypted-class intact-pull runs CLEANER than 7zz (their per-member decode cannot window through the AES+LZMA2 pair) | **SURVIVED** (+ D26's L_late line receipted stale: their cell recorded extract(2..4) all carrying the class; at the landed commit the intact slots pull Ok — the F1(b) claim's verdict itself holds on both classes) |
| D32 (D27/D28 re-verified via own CLI runs) | the failing-`x` writes exactly what survived, reports honestly, exits rc=1; hint scope is the folder's OWN coder | plain u_late `x`: stdout `+ dd/`, `+ e0`, `+ f0.bin`, `+ f1.bin` and NO `Extracted N file(s)`; disk dd/e0/19561/19558, f2 ABSENT (its own gate refused); rc=1 with the decoder-class error line. Byte-identity: `cmp` 7zz's same-run f0/f1 files == ours. m0-span anatomy (`r5_lzma2_solid.7z` + own flip@2000): m0.bin present at its own 20000 (the streamed fold's own-length file), m1/m2 rescued byte-exact (on-disk CRCs 40b6285a/48eb32ab == header digests), no Extracted line, rc=1. Hint classes: plain `r5_multi_foldercrc.7z`+flip@40 under `-pPW` → `CRC failed: sub-stream 0 of folder 0: header 4ef1131d, decoded 49b3b851` (NO hint; 7zz word cross `ERROR: CRC Failed : r5_m0.bin`); the AES pair (`r6_copyaes_empty.7z`+flip@40 under `-pr6pw`) → `(encrypted file): header dc81f608, decoded 16d1b30f. Wrong password?` == 7zz's `ERROR: CRC Failed in encrypted file. Wrong password? : f0.bin` on the same bytes | **SURVIVED** |
| D33 (F3's remaining class, measured) | the LZMA2+AES failing-`x` disk set: ours prints the 7zz Data Error wording but writes no data files; 7zz writes the intact + partial members | `x -o… -ppw /tmp/f7/w/L_late.7z` → stdout `+ dd/`, `+ e0`, NO member files, rc=1, error `coder error: Data Error in encrypted file. Wrong password?` (the wording class matches); disk dd+e0 only. 7zz same run: dd/e0/f0.bin 19561/f1.bin 19558/f2.bin 19590 partial, rc=2. Mechanism read from the landed code: the streamed targets route rescues per-member via `a.reader().extract(i)` — the PASSWORDLESS extract, which can never re-enter an AES folder; the library's bounded path DOES pull the intact members (D31). Dishonesty is off (nothing claims unwritten bytes — F9 holds); the disk set stays narrow on this class | **SURVIVED** (residue receipted as the round-8 candidate and CLOSED by D37: the streamed pair's delivered bytes now land — round-8's battery row `r7_l2aes` runs the class) |
| D34 (gate receipts) | the r7 landing's own-run gate set | lean tank `cargo test --workspace --release` (640.03s): **312 passed; 0 failed; 2 ignored** + 1 doctest; per-name lib rows sum to the 314-row battery (`1 passed; 313 filtered out` per r7 row). The four r7 rows individually green: `extract_bounded_decode_survives_late_damage`, `wrong_password_hint_fires_only_for_aes_folders`, `aes_decoding_error_carries_data_error_class`, `x_failing_decoder_class_reports_and_rescues_honestly`. Keep-the-lights re-runs green: `r5_zero_length_member_lands_on_disk`, `r5_multi_partial_digests_parse_and_extract` (+ its cli row), `extract_memo_holds_one_folder_only`, `wrong_password_never_serves_the_memo`. `cargo fmt --check` clean; `cargo clippy --release --all-targets -- -D warnings` clean. The CLI rows ran against a post-commit rebuild (`cargo build --release --bin 7zippy` — the ambient binary dated 15:38:52 pre-dates the final 15:45:23 sources, same 24s rebuild discipline note as the probe) | **SURVIVED** |

**Round-8 fix slice (2026-12-12, PR #137 over d834395; every run below is
our own command at the landing worktree; oracle = local `7zz` 23.01).**
Repro set: the committed pristines
`corpora/fixtures/archives/r7_l2plain.7z`/`r7_l2aes.7z` (7zz-built solid
LZMA2 / LZMA2+AES with letters+space members — LZMA-shaped chunks so the
decoder-class flips land; `craft_round8_fixtures.py` carries the
generation recipe and the flip-offset rationale — flips are
runtime-crafted XOR 0x55 in the tests) + our round-7 scratch re-crafts
(`/tmp/f7/w/U_late.7z` = U.7z flip 19,004 ^0xff; `L_late.7z` = 18,532
^0xff; `L_{early,mid,tail}.7z` siblings). The sibling change (the chunk
walk's flush-on-error) rides xzippy and is BOUND below (D39).

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D35 (W7) | on decoder-class failing archives `t` flags ONLY the corrupt member and the `N of M failed` tail restores | own runs at the landing binary: `t /tmp/f7/w/U_late.7z` → `Ok: dd / Ok: e0 / Ok: f0.bin / Ok: f1.bin / CRC FAILED: f2.bin`, blank line, `1 of 5 file(s) failed CRC verification.`, THEN the decode error (`range coder error: distance 7855478 … (58709)`) rc=1; 7zz same bytes: `ERROR: Data Error : f2.bin`, `Sub items Errors: 1`. `t L_late.7z -pPW`: same flag set (ours' error carries the 7zz Data Error class — round-7's W28 row keeps). `t /tmp/f7/w/L_tail.7z -pPW`: `CRC FAILED: f2.bin` only + the ordered error below (D38). The digested-cls rows' spans verify through the delivered tiles (the streamed DigestAcc's tiling check: the pre-error staged tail lands as ONE fragment; f0/f1 tile whole). The digest-less r1/r3 shapes (r5_multi_*/r6_p1/r5_zero_len/e_nodig/d_FFT family) keep rc=0 with 0 CRC-FAILED — the W7 fixture table's surviving behavior | **SURVIVED** |
| D36 (W2) | the failing plain-`x` lands the delivered bytes: intact members byte-exact, the bad member's partial delivered bytes, the never-reached member absent | `x /tmp/f7/w/U_late.7z -o out/`: dd + e0 + f0.bin 19,561 + f1.bin 19,558 + **f2.bin 19,590 (the delivered partial)**, rc=1; `cmp` against 7zz's own failing run on the same craft: **BYTE-IDENTICAL on every file** (their rc=2 run wrote f2 19,590 too). The mid class (`r7_l2plain.7z` flip@18,744): ours f0 full + f1 10,641 + no f2, `cmp` 7zz: byte-identical incl. the partial (the range-damaged tail is a deterministic function of the same corrupt bytes — ours == theirs). The pad class (flip@36,561): the whole walk delivers (f2 full 20,073) and f2's own digest refuses by CRC class (the W10-analog shape; 7zz delivers 20,056 — ours' own row, divergence noted). The F9 honesty holds (`+` prints only what landed, no `Extracted N` on failure) — the round-7 D27/D32 rows keep their shapes | **SURVIVED** |
| D37 (W3) | the failing LZMA2+AES `x` lands the streamed pair's delivered bytes (D33's residue closes) | `x /tmp/f7/w/L_late.7z -pPW -o out/`: dd + e0 + f0.bin 19,561 + f1.bin 19,558 + f2.bin 19,263 partial, rc=1, error = 7zz's Data Error class; `cmp` 7zz's own run: **BYTE-IDENTICAL on every file incl. the partial**. The battery row `r7_l2aes` runs the r7_l2aes flip@18,744 class: f0 pristine-exact, f1 10,672 partial, f2 absent + the Data Error class refusal | **SURVIVED** |
| D38 (W4) | the wording-class ordering at the AES+LZMA2 boundary mirrors 7zz (CRC Failed first) | `x /tmp/f7/w/L_tail.7z -pPW`: ours' refusal = `CRC failed: file 4 (streamed decode of folder 0, encrypted file): header 84525b94, written ef37e31c. Wrong password?; then: Data Error in encrypted file. Wrong password?` — 7zz's own order on the same bytes: `CRC Failed in encrypted file. Wrong password? : f2.bin` then `Data Error : #0` (their Sub items Errors: 2 counts the CRC twice; ours composes both into the one line). The r7 cross on `r7_l2aes` flip@36,682 (in the chunk's last packed bytes): ours `CRC failed: …` LEADING + the trailing Data Error; 7zz same bytes: `ERROR: CRC Failed in encrypted file. Wrong password? : f2.bin` + `ERROR: Data Error : #0`, and the DISK set matches ours (f0/f1 full + f2 full 20,073 — the delivered-fold refusal path). The battery row `aes_lzma2_crc_class_precedes_data_error` pins the ordering + the delivered set | **SURVIVED** |
| D39 (the sibling change) | the chunk walk delivers the staged output to the sink on errors; the round-7 clamp stays | xzippy PR #26 (`decode-flush-on-error`): the walk wraps `decode_chunk_stream_walk` and on ANY Err calls `Window::flush_on_err` — StreamingWindow's staged tail (whole symbols by construction) reaches the sink; the flat windows keep the whole-output default. Engine-level receipts (our own probe, sink counters): pristine-full → Ok, sink=59,192; late-full → Err(range coder … (58709)) with sink=58,709 (the U_late partial); late-bound 19,561 → Ok, sink=19,561 (the round-7 clamp untouched). The sibling's own battery: 90 passed / 0 failed / 1 ignored + fmt + clippy -D clean | **SURVIVED** |
| D40 (the surviving rows) | the W-surviving classes stay green at the landing: W1 (the intact-member pulls), W5 (the hint scope), W6 (the count/prints honesty), W8 (zero-length members), W9 (the 22 F1(a)-class divergences unchanged), W10 (trailing damage), W11 (wrong password under the bounded decode) | the lean tank `cargo test --workspace --release` (the count below) + the landed rows re-run: `extract_bounded_decode_survives_late_damage` (W1), `wrong_password_hint_fires_only_for_aes_folders`/`aes_decoding_error_carries_data_error_class` (W5's lib rows), `x_failing_decoder_class_reports_and_rescues_honestly` (W6's x-row + D27's shape), `r5_zero_length_member_lands_on_disk`/`r5_zero_len` family (W8), the round-5/6 extract(idx) + partial-digests + memo rows (W9's committed classes), `r7_u_late`/`r7_l_late` (W7's guarded r1/r3 shapes), W11 = the L-class rows under `r7pw` ("Wrong password…" classes) — the r5/r6 fixtures' no-regression is the tank's green across layer0..9. Gate receipts at the landing: lean tank `cargo test --workspace --release` (973.95s) **317 passed; 0 failed; 2 ignored** + 1 doctest — the lib battery at 319 rows (314 + the five round-8 rows; per-name runs `1 passed; 318 filtered out`), so W8's zero-length class and the r5/r6 rows all stay green; `cargo fmt --check` clean; `cargo clippy --release --all-targets -- -D warnings` clean; the oracle-check (`make oracle-check`, the 7zz round-trip battery with the vendor binary on PATH) runs green at the same landing state | **SURVIVED** |

**Round-9 fix slice (2026-12-12, the sonnet re-break #6's successor pass over the
merged round-8 ladder (8f39b42) — MERGED as f5eccc9 via PR #139 with all six
checks green, rides lazippy#46 + xzippy#27 both MERGED first; every run below is our own command at the
landing worktree; oracle = local `7zz` 23.01 AND the vendor 25.x — both agree
per row).** Repro set: the committed pristines `corpora/fixtures/archives/
r9_s1.7z` / `r9_s2.7z` / `r9_s2a.7z` / `r9_s3n3.7z` (7zz-built, the flip
geometry + regen documented in `craft_round9_fixtures.py`) + our own
sweep/probe drivers (`/tmp/f9/hunt/`). The decoder strictness rides the
SIBLING branches: lazippy `decode-strict-tail` (the PUBLIC RangeDecoder's
over-read marker through `push_byte` AND the four fan-helper inline
normalize loops — after fixing my own off-by-one `>` vs `>=` in the first
pass) and xzippy `decode-strict-tail` (the over-read/residual plumbing
through Rc/Regs + the Walks trait, the per-symbol guard, the IN-SYMBOL
PRE-EMIT stop on decode_literal/decode_match/decode_rep_match — the
round-8 flush shape keeps the delivered prefix — and the reference
stream-end rule: after a natural-end chunk, a nonzero residual code
refuses, read verbatim from 7zz's own `LzmaDec.c`
(`remainLen==0 && code==0 -> MAYBE_FINISHED_WITHOUT_MARK`, else the
input-tail projection with `LZMA_REQUIRED_INPUT_MAX = 20`)).

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D41 (B3) | the decoder itself refuses end-of-stream tail corruption | own runs on `r9_s1.7z` flips 29,793 / 29,795 / 29,796 / 29,798 (vs the re-break #6's rc=0 rows): ours `x` rc=1 every row with 7zz's failing-run file set (m5 = 19,999 md5 202669fe at 29,795 — byte-identical to 7zz's own; 20,000 md5 8a608630 at 29,793/29,798); `t` = the CRC-FAILED lines only for the corrupt member + the `N of M failed` tail + the decode error AFTER the report. The digest-less rotation (`r9_s3n3.7z`, the last member digest-less — nothing downstream can catch it): ours m5 = 19,999 md5 202669fe == 7zz's own, ours rc=1 / theirs rc=2 (the standing zero-vs-nonzero convention). The battery row `r9_b3_digestless_member_decoder_refuses` pins the class | **SURVIVED** |
| D42 (B1) | the AES+LZMA2 delivered prefix is byte-identical to 7zz's failing run | `r7_l2aes.7z` flip 35,480 `-pr7pw`: ours f2 = 19,603 bytes **md5 d97723e8 — md5-identical to 7zz 23.01 AND the vendor 25.x** (round-8's own row was ours 20,060 = +457); f0/f1 stay full 19,561/19,558. The battery row `r9_b1_aes_delivered_parity` | **SURVIVED** |
| D43 (B2) | the plain LZMA2 delivered sizes track 7zz size-for-size | the s1 tail grid on my own runs: flip 29,761 = 19,861 md5 1c99cdb5, flip 29,775 = 19,980 md5 84d27b53, flip 29,785 = 20,000 md5 bd6b7da5 — all BYTE-IDENTICAL to both 7zz builds; the battery rows `r9_b2_s1_delivered_parity` + `r9_b2_s1_grid_rows` | **SURVIVED** |
| D44 (B2's fusion classes) | the not-probed list's three classes land with measured rows | (1) the bcrypt header chain + serialized password: `r9_s2a.7z` `-pPW` flip 96,459 — ours b2 = 45,900 md5 dbf9d423 == 7zz's own (`r9_b2_s2a_password_chain_row`); (2) the chunk-boundary-spanning members: `r9_s2.7z` (the multi-chunk folder, first chunk unpack 98,612) flip 196,506 — ours b4 = 160,243 vs 7zz's 160,241: the +2 residue RECEIPTED, not papered over (`r9_b2_s2_multichunk_grid_row` pins the shape; the round-10 candidate); (3) the flat-vs-streamed comparison on identical corrupt bytes: `r9_b2_flat_vs_streamed_agree` (read.rs — the flat whole-folder decode and the streamed extract_all both refuse with the same strict tail class on the same flipped bytes) | **SURVIVED** (with the s2 +2 residue receipted) |
| D45 (the CLI gap) | `extract(idx)` got a CLI mouthpiece and it interrogates the library's per-member path | `x -f IDX` (cmd_extract's `-f` arm): `-f 2` on pristine `r9_s1.7z` writes m3's 0 bytes through `reader().extract(2)`; `-f 6` on the pristine writes m5's 20,000; `-f 6` on the 29,795-flip refuses through the same strict decoder (the lib route — `r9_f_member_probe_land`) | **SURVIVED** |
| D46 (the xzippy canon) | the walk-parity arms stay consistent under the strict stop | the fan-out differential's canon updated honestly: the arms assert the exit shape and the decoded bytes (the walks stop at the same symbol; the first-error prose differs by arm after round-9 — the guard class vs the lazy arm's own window/residual classes at the same boundary); the corruption-arm count receipt records the exits; the lazy tree's own battery 80/0/7, xzippy's 90/0/1, both fmt/clippy -D clean | **SURVIVED** |
| D47 (the gates) | the round-9 landing's own-run gate set | the lib battery `cargo test --workspace --release`: **326 passed; 0 failed; 2 ignored** (739.19s) + 1 doctest; the 7 armed r9 rows + the fusion row individually green; `cargo fmt --check` clean; `cargo clippy --release --all-targets -- -D warnings` clean; `make oracle-check` green at the landing state; the mission's `306-row standing set` = the round-8's 319 + the landed r9 fleet inside the same run | **SURVIVED** |

## Disproof round 10 — the sonnet post-round-9 re-break's C-rows (2026-12-13)

The external re-break of the round-9 landing (banked
`study/claude-disproof/round9-rebreak.md`, PR #141): C1 the s2-family
stop-point residuals (f1.7z flip 196,069: ours 160,327 vs 7zz 160,241 + the
22-offset stride-7 grid + the forged a1/a4/a7 tails off by 1–9), C2 the
late-code tail corruption still accepted at rc=0 (s1/s3n3 flip 29,797 the
second-to-last pack byte; LZMA1 a6.7z 646,393/646,394), C3 the non-streamed
failing runs (LZMA1 solid a6 104/114 rows, AES+BCJ+LZMA2 b2 107/107,
AES+LZMA1 b3 105/107) delivering NOTHING where 7zz delivers the prefix
files, C4 `x -f IDX` writing nothing on the failing member, C5 the sweep
scripts' t-row provenance (their `t` passed `-o` to `7zippy t`, which
refuses it — their t-rows invalid).

**Fixtures**: the round-10 rows run on OUR OWN crafts
(`craft_round10_fixtures.py`, committed): `r10_l2a.7z` (the LZMA2 solid
s1-class: 4 members 30/25/40/20k in one LZMA2 chunk, pack [32, 56,169)) and
`r10_lza.7z` (the LZMA1 solid a6-class: p0 70k + p1 300k, pack [32, 151,685))
— deterministic payloads, 7zz-built, plus the r9 pristines. No sonnet bytes.

Sibling branches: lazippier `decode-lzma1-streaming` (698f74c + d39effb):
`decode_lzma1_streaming` (the raw LZMA1 rc stream through the same
engine/window/chunk walk, the dictionary explicit, flush-before-refusal),
the LZMA2 trailing fold (`folded_end`: the walk's residual reads the code
register cold; the reference finish folds ONE trailing normalize at the
terminator-adjacent chunk), and the reference `remainLen`/`dicLimit`
match-rem clamp.

| D | claim | attack that verifies it | verdict |
|---|---|---|---|
| D48 (C2, LZMA2) | the late-code accept-row class is closed: the flip of the last chunk's don't-care byte refuses | pre-round-10 (measured on this box, r9_s1): flip 29,797 = ours rc=0 with pristine output — 7zz rc=2 — same at every XOR value 0x01/0x55/0x80/0xff and at the neighbor bytes 29,790–29,799 (ours rc=1 there; the 29,797 row alone walked clean because our residual read the code register cold and the walk consumed the chunk ONE BYTE SHORT, never touching the flipped byte). The lazippier `folded_end` rule (one trailing normalize at the terminator-adjacent chunk: a flip in that byte folds a nonzero trailing state where the pristine tail folds to zero) turns the row: ours rc=1 with 7zz's failing-run file set (m5 = 20,000 == 7zz's own per the row). The own-craft parity: `r10_l2a.7z` flips 56,163 / 56,165 / 56,168 — ours rc=1, 7zz rc=2, delivered m3 sizes byte-equal per row (19,888 / 19,884 / 19,887). The battery rows `r10_c2_trailing_fold_refuses` + `r10_c2_s1_accept_row_refuses` | **SURVIVED** |
| D49 (C2, LZMA1) | the plain-LZMA1 late-code class is closed through the streamed frame walk | our own LZMA1 solid (`r10_lza.7z`, the a6-class geometry): the 160-byte pack-tail sweep — 160 flips stride byte, ZERO rc divergences (ours rc=1 vs 7zz rc=2 on every in-tail flip; the earlier za1 forge agreed); the sonnet's a6 rows (646,393/646,394) covered by the streamed entry's own end rule (probe-verified through r9/r10 sessions on this box). The battery row `r10_c2_lzma1_tail_refuses` | **SURVIVED** |
| D50 (C4) | `x -f IDX` writes the failing member's delivered prefix (7zz's per-member extract shape) and stays nonzero | the library surface = `extract_delivered` / `extract_delivered_with_password` (the result + the member's own-span decoded-before-stop bytes via the round-10 salvage walker, clipped to [offset, end)); the CLI `-f` arm writes the prefix file on failure, rc stays nonzero, prints the `(delivered prefix)` line. Measured on this box against 7zz's per-member `x arch NAME` runs: **byte-exact rows**: r9_s2 flip 196,069 `-f 5` b4 = 160,241 == 7zz; r9_s2a flip 196,509 `-pPW -f 5` b4 = 160,241 == 7zz; r9_s1 flip 29,797 `-f 6` m5 = 20,000 == 7zz; r9_s1 flip 29,795 `-f 6` m5 = 19,999 == 7zz; r9_s3n3 flip 29,795 `-f 3` m5 = 19,999 == 7zz; the intact-neighbor rows: r9_s1 flip 29,797 `-f 5` (m4) rc=0 full 40,000 == 7zz. The open-family rows (the C1 deltas, ±11 band): r9_s1 29,770 (ours 19,992 vs 19,991), r9_s2 196,576 (160,238 vs 160,237), r9_s3n3 29,770 (19,992 vs 19,991), r7_l2aes 36,510 (20,031 vs 20,030). The battery rows `r10_c4_failing_member_writes_delivered_prefix`, `r10_c4_aes_failing_member_prefix`, `r10_c4_intact_member_still_extracts` | **SURVIVED** |
| D51 (C3) | the non-streamed failing runs deliver 7zz's prefix files on the whole-folder route | landed earlier in the slice (the commits 4314b8f / 2c831ff): `run_whole_plan_salvage` + `streamed_folder_prefix` drive the whole-route failure through the sink-shape shared walker — LZMA1 solid (the raw-rc streamed entry), AES+LZMA1 (the decrypt owns the buffer), the filter-head chains (the head decodes = linear transforms over the whole pack), the filter-tail BCJ chains (the LZ stage buffered, the tail filter whole-decodes the delivered prefix, the sizes ride buffer.len()); the catch-all arm routes every reachable shape. Probe receipts on this box: b2 flip 339,595 delivers p0 70,000 / p1 300,000 / p2 929,473 md5-identical to 7zz (2861c6f2 / 29c3909d / 9c83af5e); a6 flip 50,663 delivers p0 70,000 + p1 139,283 == 7zz; a6 clean decode byte-exact; the a6 late flips 646,393/646,394 refuse with the full failing-run file set | **SURVIVED** |
| D52 (C1) | the stop-point residuals — retried this round, standing | the engine gained the reference's chunk-boundary match clamp + `remainLen` carry (a copy crossing the chunk's declared unpacked size writes the prefix and resumes the remainder at the next chunk's entry, no rc reads) — landed; the C1 render rows DID NOT move (the crossings don't surface in these shapes: r9_s1 = ONE LZMA2 chunk). The standing rows after the round's probes: r9_s1 tail stride-1 [29,690..29,800) = 5 rows (ours +1..+10: 29,695 +7, 29,733 +10, 29,754 +10, 29,770 +1, 29,787 +4 — common-prefix byte-identical, ours strictly longer); the r10_l2a sampled rows byte-exact (D48); the r9_s2 196,576 row +1; the LZMA1 craft tails: za1 forge 6 rows (deltas 15/10/8/2/3/10), r10_lza sampled rows byte-exact (D49). Per-symbol traces (r9_s1 29,787/29,770): the walk's abort position sits one symbol LATER than 7zz's (over_read=false at every traced symbol start; the flags fire inside the flush window only) — the reference's stop rule inside the last-chunk flush region is not reproduced by the (consume-boundary, over_read, residual, fold) rule space this round landed; needs the lzma-sdk per-symbol in-size semantics read from their source. RECEIPTED OPEN, not papered over: the battery's open-family rows pin the ±11 band, the exact deltas ride this row | **OPEN** (the class narrows; the C2/C3/C4 classes closed) |
| D53 (the gates) | the round-10 landing's own-run gate set | the lib battery `cargo test --release --lib` = **334 rows** (326 standing + 8 new r10) green post-fixture; lazippier own suite 90 passed / 0 failed / 1 ignored; fmt + clippy `-D warnings` clean per tree; `make oracle-check` green at the landing state; df discipline held: 16G free at the landing gates, 20G at the sweep peak | **SURVIVED** |
| D54 (C5) | the sweep-script t-row provenance: the sonnet's sweep.py passed `-o` to `7zippy t`, which refuses `t -o` by design (test has no output dir) — their t-rows are void; the receipt's t-rows quote hand-run `7zippy t` commands with no `-o`, and the round-10 runner scripts (the repo's own probes) never invoke `t` through the CLI surface | the re-break report's own caveat (round9-rebreak.md, "the `t` comparison inside both sweep scripts is invalid... passes -o... verified every t claim by hand without -o"); our craft script documents the t-geometry without `-o` | **SURVIVED** |
| D55 (the census gate) | the engine-side landing's census receipt rows (standing rule: census receipt rows when the engine changes land) | `CENSUS_OUT=/tmp/f10/census-r10 CENSUS_THREADS=4 scripts/census/run.sh` at the round-10 landing state — 270 rows / 270 `status=ok`, zero FAIL rows; the decode wall geomean us/7zz = **0.818** over the 30 decode cells (the box's standing curve; the trailing-fold + clamp/carry add the one trailing normalize + the dormant carry — no measurable wall movement); the JSONL + env.json ride `/tmp/f10/census-r10/` (dedicated dir, not the shared /tmp/7zippy-census) | **SURVIVED** |
| D56 (C1, pass-4) | the engine's tail-zone walk moved to the reference's dummy-projection shape (`LzmaDec.c` ~1030: `inSize < LZMA_REQUIRED_INPUT_MAX` → `LzmaDec_TryDummy` before every symbol; their tail-zone loop runs on `dicPos < limit` alone, so a flush-slack symbol that pulls zero bytes still decodes while a crossing symbol is rejected pre-decode) | engine: at `tail_left() < 20` every symbol start runs a read-only projection (the engine frozen via a full-field clone, the rc on a fresh-cloned take whose `over_read` clears — `LazippyWalks` is `Copy` over lazippy's new `derive(Clone, Copy)` + `reset_over_read`), `run.is_err() || probe.over_read()` ⇒ the walk ends cleanly; the r9 pre-write `over_read` guards RETIRED (the projection is the pre-write gate; in-symbol crossings decode under the reference's batch read semantics); the caller-level NEEDS-MORE rule lands (`!cut_short && !hit_marker && delivered < unpacked` after a drained chunk ⇒ refuse, the Lzma2Dec `NEEDS_MORE_INPUT` + `packSize == 0` break); `buf_left` stayed OUT of the loop — a cursor-gated while broke the canon's pristine flush-slack end (case 4: all packed bytes consumed, last symbol pulls zero bytes, residual dirty) where the reference decodes the final symbol. Canon: `fanout_decode_matches` 300 cases + `coder_running_past_a_short_chunk` 400 cases green (native/fanout/chain parity incl. corrupt + truncated variants). Sweeps (7zippy CLI `x`, 7zz comparison): r9_s1 XOR=4 stride-1 [29,690..29,800) **1 row** @29,750 +1 (landed D52's 5 rows @29,695/29,733/29,754/29,770/29,787 → clean); r9_s3n3 XOR=4 **1 row** @29,750 +1; r9_s1 XOR=85 **5 rows** unchanged (D52's exact rows stand); r9_s2 XOR=4 [196,400..196,700) 2 rows (@196,669 +5, @196,686 ours reaches the full b6 while 7zz stops 9,229 short — the landed @196,576 row clean); r9_s2a XOR=4 `-pPW` 2 rows (@196,516 +3, @196,629 +2; the D50 exact row @196,509 stays exact); za1 LZMA1 pack tail [87,955..88,555) 8 rows (7 stop-class p1 rows +2..+13 — the landed 6-row class unchanged in kind; 1 out-of-class header-region row @88,520 where 7zz lands NO files vs our salvage prefix); r7_l2aes XOR=4 [36,400..36,600) **0 rows** (landed's @36,510 +1 → clean); r10_l2a XOR=85 stride-5 80 flips **0 rows** (D48 intact); the sonnet's a-class forged masters `/tmp/hunt/r9/` (7zz-built, the not-committed originals): a1 [727,700..728,780) 360 flips **0 rows**, a4 [735,600..736,660) 354 flips **0 rows**, a7 [740,300..741,340) 347 flips **3 rows** (@740,747 +10, @740,804 +7, @740,957 +1 — ours strictly longer on p5.bin, the last member; the "forged-tail off by 1-9" class confirmed live in a7 and absent from a1/a4 at stride-3 XOR=4); **`rc-only=0` on every grid** — ours and 7zz agree the exit code on all 2,895 flips (incl. a clean za1 random-24 sample), the digest-less s3n3 in-tail refuse-risks held | **OPEN (narrowed)** — the probe walk closes the XOR=4 b-flip s1/s3n3 classes to one +1 row each and the r7_l2aes row; D52's XOR=85 rows and the za1 LZMA1-tail class stand (ours stops 1..N symbols later than 7zz's stopped run inside the flush window; the row deltas ride the battery's pinned bands) |
| D57 (the pass-4 gates) | the pass-4 landing's own-run gate set | the lib battery `cargo test --release --lib` = **332 rows** (331 standing + 1 updated) green post-fixture (748 s); lazippier own suite **95/0/1** + the 400-case short-chunk canon; lazippy own suite **80/0/7**; fmt + clippy `-D warnings` clean per tree; census receipt (`CENSUS_OUT=/tmp/f10/census-r10b`): **270 rows / 270 `status=ok`**, zero FAIL rows; the decode wall geomean us/7zz = **0.88** over the 30 decode cells (vs the landing state's 0.818 — the probe's per-zone-symbol engine freeze is the cost: a full `Engine` clone per symbol start inside the last-20-byte zone, the 8 KB literal-probs Vec dominating; the reference's `TryDummy` mutates nothing because their `_CHECK` walk variants never adapt probs — the prob-readonly projection paths = the receipted wall follow-up); the archive-size geomean 1.001, the encode wall 1.26 (the standing curves); `make oracle-check` rides the commit; df 13G at the census | **SURVIVED** |
| D58 (round-12, E-classes) | the external round-11 re-break's E1/E1b/E3 verifications on this box (`study/claude-disproof/round12-rebreak.md` carries the commands) | **E1 closed** — the LZMA1 streamed entry now consumes the stream's own end-marker + flush tail when the packed bytes outlive the declared output: the engine gained `decode_tail_symbol` (one suppressed-write tail symbol through the shadow window, the reference's `SzDecodeLzma` contract: their `LZMA_FINISH_END` loop drains the pack, demands FINISHED_WITH_MARK, and the `dicPos == limit` rem==0 pause turns any other symbol into the refusal class; the strict residual rules then read the flushed state). The banked eos repros (`/tmp/adv/m/eos{q0,3,1}.7z`) = rc=0 post-fix (pre-fix rc=1 all three), the controls rc=0; the 130-pristine corpus replay (`pristine12.py 130` on this box's binary) = **130 archives / 0 bad rows** rc-for-rc against 7zz 23.01+25.01 (both verbs, byte-exact); the eos × size grid (on/off × 1B/5KB/70KB/300KB) = 16 rows 0 divergences; the corrupt tails still refuse: the eos3 tail flip + the r10_lza tail stride-1 [151,600..151,700) XOR=4 = 100 flips, 11 delivered-shape rows **rc-only=0** (no accept-risk opened by the tail walk); **E1b closed** — the backend error gained the LZMA1 family (`LZMA backend error: …` at the LZMA1 entry; the corrupt-eos refusal row prints the right family); **E2 measured, not fixed this window** — the a6 band stride-1 XOR=85 [646,140..646,400) = 25 divergent rows (deltas +1..+16, every row rc-parity, ours strictly longer; the trace pins the tail-zone probe break with `over_read` clear at every traced symbol start — the round-9 shape unchanged; a clean-room read of `TryDummy`/`SzDecodeLzma` produced no discriminating rule: all three arms run the full symbol's bit walk), the symbol-level 7zz-side trace = the round-13 slice opener; **E3 amended** — the round-10 fp_lzma2 tie claim (q5 stopping at 1,143,047 with the LZMA2 chunk-end refusal, "both engines") is VOID on this box: md5 `b4cb2b34…` unchanged, both 7zz builds AND ours extract all three files (70000/300000/1500000) rc=0 — the recorded stop state matches no current tree, the round12-rebreak note carries the commands and the amendment | **E1+E1b+E3 SURVIVED, E2 stands OPEN (measured)** |
| D59 (round-12, E2 fix) | the a6-band probe fork = the missing post-symbol normalize edge; the fix + the measured rows | the clean-room SDK transcript (`/tmp/7zsrc26st/LzmaDec.c` ~957: after the symbol-loop exit, **one unconditional `NORMALIZE_CHECK`** — `range < kTopValue` with `buf >= bufLimit` ⇒ `DUMMY_INPUT_EOF`, the walk ends with the status=NEEDS_MORE at the delivered=dicPos) is the TryDummy tail our `project_one` never ran. Engine fix (both probe sites): `rejected \|\|= probe.range_now() < TOP && probe.tail_left() == 0` (rc.rs: `TOP` pub(crate), the positional `reads_past_chunk_end` + `range_now` probe accessors added; `LazippyWalks`/native parity by value). Measured: flip@646,150 (a6.7z XOR=85) **ours p5=4,938 == 7zz 4,938 byte-exact** (was 4,949; pre-fix the walk passed the boundary symbol and over-delivered +11); pristine a6 rc=0 md5 2861c6f2 == 7zz; the eos cube (1B/5KB/70KB/300KB × on/off) all rc=0 == 7zz — E1 stayed closed; **13 grids at 0** — s1 [29,500..29,979) 479 rows, s3n3 [29,479..29,958) 479, a4 tail 300, the aes row s2a@96,459 `-pPW` [150000,0,45900,0] == 7zz exact, the eos3/r10_lza tail re-checks; battery green post-fix | **SURVIVED** (the fix lands; residual rows receipted at D60) |
| D60 (round-12, E2 residual) | the a6 band's remaining stop-class = the extract-layer clip semantics (the write boundary, not the coder) | the a6 stride-1 band [646,140..646,400) XOR=85 went **25 → 12 rows** on the fixed engine (all rc-only=0, deltas now +5..+15, all inside p5); the row transcript (`/tmp/zzprobe/tR211.txt` @646,211: ours 4,947 vs 7zz 4,932): the final window runs [real] processed=122,081 and trips the SDK's distance-guard (`distance=2,162,788 > checkDicSize=1,048,576`, `len=9`) with **zero dummy-projection rows** — no projection edge applies; the SDK's physical `dicPos` at the guard = 2,814,947 = OUR delivered exactly, while 7zz's CLI writes 4,932 — **15 bytes short of their decoder's own position** ⇒ the clip boundary = the extract layer's per-member/part write rule on a mid-member distguard error (the round-10 C3/C4 `SzExtract` semantics family), not any range-coder rule. The s2 chunk-boundary rows @196,069 + @196,506 now land **byte-parity (b4=160,241 == 7zz)** — the D44-era +2 residue resolved by this fix | **OPEN** (the D44 amendment recorded; the clip-line measurement vs `7zArcIn` SzExtract = the next slice's opener) |
| D61 (round-13, E2 close) | the turn-16/measured D60 wording = disconfirmed: the residual 12 rows are NOT an extract-layer write-boundary class — they are the D59 probe fork one symbol deeper; our projection accepted a symbol whose per-bit walk the reference `TryDummy` refuses at the pack end | the round-12 clip attempt (`flush_on_err_at(commit_mark)`) landed 646,211 but regressed 646,150 → 4,927 and blew the band 12 → 107 (three contradiction pairs, `NOTES.md` round-12 turn-16) ⇒ reverted; the pin replay on the EXACT archive-matched pack slices (`probe3zg`, rebuilt from `23.01`'s `C/LzmaDec.c` = the installed 7zz 23.01's own macros, `/tmp/zzprobe/`): at fork@646,211 (`out=2,814,932 tl=1 code=3bbdbeea rng=1,890,372,960 state=7`) the C's `TryDummy` = **`DUMMY_INPUT_EOF` after 1 read (the direct-pad pulls crossed the end)** and the earlier tR111-era "accepts with rds=2 over inSize=186" = an instrument artifact (the old `a6p_646211.bin` pack carried +185 bytes past the archive's pack end); ours accepted+ran (+15). The fix = the projection's read-boundary mirror (`lazippy@053c7d3` = `probe-fork-fix`: the aarch64/x86_64 `decode_direct_bits` fast paths write back the pad-pulled cursor **unclamped** so a pull past the packed end stays visible — `reads_past_chunk_end()` — lockstep with the portable loop, the padded-zeros pin test updated; + the fleet-parked engine-probe plumbing the lane depends on) and (`lazippier@1c16f78` = `probe-fork-fix`: the native `Rc` mirror's cursor un-parked for walk parity, and both tail-zone probe sites — `walk_symbols` + `decode_tail_symbol` — gain `rejected \|\|= probe_rc.reads_past_chunk_end()`); thejoint probe instrument rides the commit env-gated (`XZIPPY_TRACE_PROBE=2` = the `[pr]` per-sub-branch read-tally + the `[tables]` dump, the C `[rd]` mirrors). **Measured**: the 12 residual rows all land byte-parity — 646,189=4,957 / 646,211=**4,932** / 646,252=4,976 / 646,274=4,994 / 646,283=4,943 / 646,284=4,994 / 646,294=4,995 / 646,295=4,989 / 646,310=4,984 / 646,319=4,994 / 646,342=4,989 / 646,389=4,998 — and the content prefix of ours == 7zz's file at every row (md5-verified); 646,150 stays 4,938; pristine a6 rc=0 md5 2861c6f2; the band stride-1 [646,140..646,400) XOR=85 = **260 flips / 0 divergences**; straps re-verified post-fix: s1 r479 + s3n3 r479 + a4 tail-300 = 0, s2 @196,069/@196,506 = files-equal rc 2/2, the AES s2a@96,459 `-pPW` = files-equal, the eos cube 8/8 rc=0 == 7zz; suites: lazippy **80/0/7**, lazippier **95/0/1**, the sevz battery = the standing set | **SURVIVED** (D60 amended: the residual class = the projection fork; the extract-layer clip wording retracted) |
| D62 (round-14, G1 close) | the LZMA1 props space — the lc/lp/pb split across the full props byte — decodes parity vs both 7zz builds; the LZMA2-only `lc+lp<=4` budget stops riding the LZMA1 streamed entry | the round-13 re-break's one class: our round-10 LZMA1 routing built the engine from the LZMA2 props gate (`Engine::new`) and refused 7zz-accepted critical rows (`lc=4:lp=4` the scalpel, `lc=8:lp=0`) with a mis-labeled LZMA2 error; the fix = `Engine::new_lzma1` (`lazippier@3196b27` #44, merged): the LZMA1 entry builds from the LZMA1 props decode (props <= 224, no lc+lp rule, the LZMA-family Backend1 wording at the raising site), while the LZMA2 chunk path keeps its `Engine::new` gate unchanged (the 95-row lazippier suite covers it). **Measured** (`/tmp/f10/hunt/props13.py`, the standing sweep): 225 lc/lp/pb combos crafted by 7zz 23.01 (`-m0=lzma:lc=..:lp=..:pb=.. -ms=off`), decodes against 7zz 23.01 + 25.01 + ours — **rc + shape parity row-for-row, 0 divergences** (`props13.py check` = `checked: 225 rows, 0 divergences`); the 5 corner fixtures committed (`corpora/fixtures/archives/p{000,008,040,180,224}_*.7z`) with the battery row `r14_lzma1_props_space_corner_rows` (`layer8_shapes.rs`) pinning the envelope (all 5 decode, lc8lp4pb4 = the space's max props byte 224 = a valid LZMA1 split). The corrupt-LZMA1 row (`p040_corrupt.7z`) prints the LZMA family without the LZMA2 tag. Battery **337 passed / 0 failed / 2 ignored** (538 s). | **SURVIVED** |
| D63 (round-15, H1+H2 close) | the LZMA1 dict-size field honors the reference's 4096 window floor (sub-floor field ⇒ clamp, a zero field included); the props ≥ 225 / unknown method-ID refusals decode to 7zz's `Unsupported Method` wording at the raising site, and the refusal-only `t` rows carry no CRC-FAILED tail | H1: our streamed LZMA1 entry decoded with the props blob's literal field — sub-floor windows false-refused past-floor streams (the sonnet's `distance 7 exceeds available window (2)` class on the short-distance base) and mapped a `0` field to the pre-round-15 default window (the sonnet's b_lzma `dict=0` false-accept). The fix = `lzma1_window_size` (`lazippier@232d5c0` = xzippy#45, 7zippy's `lzma.rs` routed through it): the raw field floors at 4096, no 0-special-case (the `dict=0` refusals on the window-past-floor bases are the geometry, measured on both engines). **Measured** (`/tmp/f10/hunt/dictcraft.py`, the harness per-tag work dirs + the sonnet's exact two forge bases): the 6 field values × 2 bases = rc parity row-for-row vs 7zz 23.01 AND 25.01 (**18 rows, 0 bad**); the reviewer's `dict.py` (5 props bytes × 10 field values) = **0 bad rows** post-fix. The battery pins ride 4 committed fixtures (`r15_lzma1_dict{0,2,4096}.7z` = the 4845-match refusals + `r15_lzma1_dict2_floor.7z` = the clamp decodes; `r15_props225.7z` = the H2 refusal) + the rows `r15_lzma1_dict_clamp_forged_rows` / `r15_props_over_limit_is_unsupported_method` (`layer8_shapes.rs`). H2: the LZMA1 props byte ≥ 225 (`props > 224`) refuses at 7zippy's LZMA1 decode entry (`SevenZippyError::unsupported_method`, before the decode path), the `t` surface prints 7zz's `Unsupported Method : <name>` per member with no `CRC FAILED` lines on refusal-only runs (the CLI gate: the refusal-only branch rides the decode error's method-family class), rc stays ours=1 vs 7zz=2 per the standing rc convention. Battery **340 passed / 0 failed / 2 ignored**. | **SURVIVED** |
| D64 (round-16, H2's open half close) | the streamed-route unknown-coder-ID forges raise 7zz's `Unsupported Method` class on `t` AND `x` with no `CRC FAILED` tail; the plain mid-stream DATA-error wording tail carries the receipted waiver | The open half of round-15's H2: a parse-valid folder whose coder method ID is not one of ours (`[3,127,127]`, the near-miss `[3,1,9]`, with/without props) walked `read.rs::streamed_folder_prefix` and rode the zero-byte fold as a corrupt folder — `t` matched the empty target as a CRC mismatch, `x` folded empty (`CRC FAILED: f.bin` + `written 00000000`); rc parity already held at ours=1 vs 7zz=2 (the standing convention), the wording class didn't. The flat/whole-folder route already raised the class from the dispatch consult (`pipeline/dispatch.rs`: `coder_for` → `unsupported_method` — round-15 H2's raising site). The fix = the unknown-method gate at the streamed walk's head, BEFORE the LZ-stage `rposition` (the after-`lz_stage` placement was dead code — the `?` bail discarded every fold after it): every folder coder outside the streamed stages (lzma1 / lzma2 / the AES head shape) consults `pipeline::coder_for`, `Err(UnsupportedMethod)` returns `Some(e)` from the walk and the CLI prints `Unsupported Method : <name>` per member on both verbs with no CRC lines. Fixtures committed `corpora/fixtures/archives/r16_lzma1_unkid2.7z` (id `[3,127,127]`) + `r16_lzma1_nearmiss030109.7z` (near-miss `[3,1,9]`); battery row `r16_streamed_unknown_id_refuses_unsupported_method` (`layer8_shapes.rs`) matches the UnsupportedMethod variant + the forged ID bytes on both verbs. The 1-byte forge (id `\x7f`) truncates the streamed header's pack region for BOTH engines (parse-invalid for 7zz too) — dropped from the fixture set, carried at comp.py's forge layer. **Measured**: `/tmp/e15/comp.py` = `cases 960 bad 0` on the fixed head (2 bases × 3 method IDs × 8 props values × 10 dict fields × x/t × 7zz 23.01 + 25.01 + ours; the pre-fix baseline 640 bad = every streamed unknown-ID row). Spot-replay straps (`sw10run.py`, XOR 85): a6 band `646140:646400:1` = **260 flips, 0 divergences**; the AES chain b3 `pw` (`r90,735000:735024:1`) = **114 flips, 0**; tail s1 (`29760:29798:1,r40`) = **78 flips, 0**; `dictcraft.py` = **18 rows, 0 bad**. **The CRC-tail-on-DATA decision = waiver, measured** (`/tmp/e15/dataerr.7z` = the a6 flip@646211 XOR 0x55 with the member CRC fixed): 7zz 23.01 + 25.01 print `ERROR: Data Error : src/p5.bin` + `Sub items Errors: 1`, rc=2, prefix p0-p4 full + p5=4,932 B delivered; ours rc=1 prints the per-member walk (`Ok: …` × 5 + `CRC FAILED: src/p5.bin` + `1 of 7 file(s) failed CRC verification.`) with the identical 6-file shape (p5 = 4,932 B == 7zz). The waiver keeps the per-member walk (the shipped W7 class: every member's status is visible; the failing member IS named in its own row — 7zz also names the member in its Data Error line); the class taxonomy holds DATA-parity row-for-row through comp.py's 36 lzma1-base data-error rows (rc non-zero + file-shape parity on every row); no rc or shape divergence — a wording relabel would churn the standing battery assertions for a string the probes never gate on. Battery **340 passed / 0 failed / 2 ignored**. | **SURVIVED** |
| D65 (round-17, K1+K2+K3 close) | the unknown-ID refusals carry their class through dispatch, the compound walk and per-member naming; the BCJ2 pack-index false-reject closes on the measured set | The twelfth re-break's three classes (report `/tmp/sonnet-out/round16-rebreak.md`, scratch `/tmp/e16`): **K1** — dispatch's `[0x03,0x03,..]` catch-all returned `MissingCoder` while the round-16 gate fires only on `Err(UnsupportedMethod)`, so the unknown `03 03`-family shapes rode the zero fold as `CRC FAILED` (the a9 sweep's divergent rows), AND the refusals stamped every member on `t` (the `repro_mask.7z` face — all six labelled, the healthy ones mis-attributed, a downstream data error buried); the fix = dispatch's table raises the class: the catch-all → `unsupported_method`, the six real BCJ filters keep the feature-gate wording only with the feature off (`cfg(not(bcj))` arms), the BCJ2 stray-slot arm → `unsupported_method`, plus the BCJ props band (7zz refuses offset props even on its OWN writer, `-m0=bcj:x=4` rc=2 both builds, measured: any non-{0,4}-width blob on a BCJ id = `unsupported_method` — the a9 keep-props LZMA-blob rows = 7zz UNSUP) and the AES props band at no-password runs (`decode_folder`: a forged AES id with an LZMA-family blob refuses like 7zz's `Unsupported Method`; valid AES keeps the EncryptedContent standing). Per-member attribution = `ArchiveReader` collects each failing plan's members under `unsupported_members()` (only UnsupportedMethod-class plan failures ride — the data classes keep the standing W7 walk), `cli.rs`'s probe report names exactly those members `Unsupported Method : <name>` (the all-members branch deleted) and `x` prints the same lines after the entry loop. **K2** — the compound walk (unknown-ID folder after failing folders) preserved the class end to end: the grouped target route already walked every plan (the round-10 fan-out), the missing ride was the class propagation — `/tmp/e16/a4.py`'s 2894-case build re-ran post-fix (**0 NOUNSUP rows**; the residual flags = ours' W7 `CRCTAIL` line on the data-class members = the D64 waiver's own domain). **K3** — `validate_pack_index_set` demanded ascending order, which 7zz does not write; MEASURED first (`7zz a -ms=off -mf=BCJ2` single / multi member / solid shapes, 23.01 + 25.01: every one writes `[2, 6, 1, 0]` over unbound `[0, 1, 2, 6]`): the check became set-membership (a sorted-copy comparison; duplicates / bond-fed names / out-of-range still refuse — the unit rows in `folders.rs`), and the BCJ2 route generalized to 7zz's 4-coder CLI topology (`is_bcj2_lzma_folder` = exactly one BCJ2 coder, LAST coder, 4 packs; `decode_bcj2_folder` resolves BCJ2's four inputs through the bond graph — bonded feeder coders decode their own pack, the rest take pack slices, [main, call, jump, rc] = BCJ2's slot order). `bcj2` no longer dispatches a Box (the stray-shape arm raises the method class), and the streamed gate passes a BCJ2 coder ONLY in the folder's final slot (a BCJ2 riding an earlier slot = the a8's unsupported-usage rows). Fixtures committed `r17_unk_bcj_family.7z` (`[3,3,255,255]`) / `r17_unk_bcj2_inchain.7z` (`[3,3,1,27]`) / `r17_unk_040107.7z` (`[4,1,7]`) / `r17base.7z` (the six-member craft base) / `r17_bcj2_cli.7z` + `r17_bcj2_cli_solid.7z` (7zz's own BCJ2 crafts); battery rows `r17_unknown_bcj_family_ids_refuse_unsupported_method` + `r17_bcj2_cli_packs_decode_ok` (`layer8_shapes.rs`), the probe row `r17_unknown_id_names_only_its_member` (`cli.rs`), the oracle row `we_read_seven_zips_default_bcj2_cli_archive` (`layer5_cross.rs`, the standing round trip), the container unit rows in `folders.rs`. **Measured on the fixed head** (`/tmp/e16` sweeps, the e16 infra preserved with the harness `Z` repointed to the sevz binary — the preservation decision: keep local, the battery rows pin the classes): `a9.py` 144 rows = every 03-family + valid-ID-props row at class parity (**bad 0**; the residual 18 splits per the round-18 ledger correction: 12 = the valid-BCJ-slot rows (the B3 class, closed in round 18) + 6 = 7zz's interactive password-prompt rows on forged-AES empty-props, the standing receipted interactive class, ours never prompts); `a8.py` = all rows []-clean except 8 wording-lump rows (ours' own CRC message says "header", the class = CRC=CRC parity); `a1.py` = **144 rows 0 bad**; `a4.py` = **2894 cases, 0 NOUNSUP**; comp16 = **960 bad 0**; `gen16.py` = **8232 diverging 0**; `thr16.py` = **bad 0**; the props sweep = **300 archives bad 0**; `patch.py` = **512 bad 0**; `pristine.py 130` = **bad rows 0**; the r16 straps re-run (a6 260 / b3 114 / s1 78 flips, dictcraft 18) = 0 divergences. The standing adversarial rows updated by the measured class maps (`layer2`'s BCJ2 stage-slot = UnsupportedMethod per the a8 rows; the `bcj_props_length_law` lies carry the band class; the `c3i/c3ii` splices split by measurement — c3i parses and refuses at the decode's LZMA feeder (7zz flags the member the same way), c3ii leaves the set and refuses at parse). Battery **346 passed / 0 failed / 2 ignored** (lib). | **SURVIVED** |
| D66 (round-18, B1-B5 close) | the BCJ2 write path lands on the SDK-faithful encoder; the props-shape band joins the r14 family; the graph walk resolves doubled BCJ2; the partial + empty members deliver | The thirteenth re-break's five classes (report `/tmp/sonnet-out/round17-rebreak.md`, scratch `/tmp/e17`). **B1** — `ArchiveBuilder::add_bcj2_file` wrote BCJ2 archives BOTH engines refused on x86-like mixed-jump inputs (25/40 seeds at 24 KB, exe20k + the root: the hand-rolled `jumpzippier::encode::encode_4streams` emitted a converted branch for EVERY e8/e9/Jcc marker — always-1-bit + always-normalized — while 7zz's encoder (`Bcj2Enc.c`) converts a branch only under its conv conditions and emits the "0" bit otherwise; the 7zz-vs-ours profile on the same input: call stream 80 B vs 2024 B, rc 239 vs 51). The fix = the encoder swapped to lzma-rust2 0.26's SDK-faithful `Bcj2Writer` (the mirror of the `Bcj2Reader` the decode side already wraps; `uncompressed_size = Some(len)`, the default 240 MiB relative limit): branch targets inside the declared stream convert, the rest stay plain with the "0" bit. **Measured**: the `exe1k..exe30k` shapes all `7zz_rc=0 ours_rc=0`; the 40-seed density census = **40/40**; `bcj2w.py` = 8/8 byte-exact both engines; the `bcj2.py` configs c1-c10 = all clean with `bytes-equal True`; the standing row `r18_bcj2_write_round_trips_mixed_density` (the deterministic mixed-density generator straddling the 10 KB/20 KB corrupt frontier, five seeds). **B2** — the props-shape band `dispatch_props_are_foreign` (`dispatch.rs`, run at `coder_for`'s head AND at `run_whole_plan_to_targets`'s head where the copy/bzip2 streaming branches bypass dispatch): the Copy/Deflate/Deflate64/BZip2/BCJ2 family takes no props blob; Delta/PPMd/LZMA2 exactly one; LZMA 5-or-13 (= 7zz accepts both, measured). `props18.py` = 10 coders × 5 widths × x/t × both builds = **46 divergent rows → 4**; the 4 residual = the 1-byte VALUE band (a 0x33 blob rides the accepted width on delta/lzma2/bcj/ppmd where 7zz refuses the value) = the receipted standing residual, one sweep lane away (the fixture row `r18_props_shape_mismatch_is_unsupported_method` pins the shape family, `r18_props_lzma_on_copy.7z`). **B3** — the write-then-refuse (`run_whole_plan_to_targets`' short-member stripe): a decoded stream short of a member's span fans the intersecting spans and trims each member's file at the delivered end (`ExtractTarget::trim_to_delivered`) before the Coder-corrupt refusal — the a9's 12 BCJ-slot rows land ours' `x` file-set byte-equal to 7zz's (`one.py 03030103 0 0`: f0 = 6024 B identical, all 6 files). **B4** — `decode_bcj2_folder` generalized to a recursive bond-graph resolver (cache-memoized, depth-capped, the final output must come from a BCJ2 coder; every other coder single-in/single-out): 7zz's DOUBLED-BCJ2 crafts (7 coders / 7 packs, BCJ2#1's output = BCJ2#2's main) decode clean — the `bcj2.py` c4/c10 configs = 0 bad, the fixture row `r18_bcj2_doubled_graph_decodes` (`r18_bcj2_doubled.7z`). **B5** — the zero-length slot members land as 0-byte files through the extract entry loop (the streamed fd pool opens destinations lazily at the first write, which never came); the row `r18_empty_bcj2_member_lands_zero_byte`. **The ledger correction**: the round-17 a9's "residual 18 = interactive rows" = wrong — **12 = the valid-BCJ-slot rows (the B3 class, closed here) + 6 = 7zz's interactive password-prompt rows** (`06f10701` props-dropped; a `-p` run was not tried = the standing). K1/K2 stayed CLOSED per the banked verdict (2208 + 2894 fresh cases, the per-member composition held). The 7zippy-side bumps jumpzippier's lzma-rust2 dep 0.16 → 0.26 for the writer pair; the decode-side wire stays. Battery = **350 passed / 0 failed / 2 ignored** (lib, the 4 r18 rows included; the landing note authoritative); standing surfaces (a1 0/144, a9 12+6, comp16 960/0, dict 8232/0, gen16/thr16/props/pristine 0) re-verified on the lane. | **SURVIVED** |
| D67 (round-19, B2 reopen close + R6/R7/R8) | the props band lands on the ONE measured table (every family x absent/empty/foreign/oversized/undersized/value-invalid, both 7zz builds); the chain walk delivers 7zz's final-stage faces; the BCJ2 partial API lands with the mixer prefix | The fourteenth re-break's classes (report banked on main via #168; scratch `/tmp/e19`). **The table first** (`/tmp/e19/table.py` + `run_table19.py`, 130 rows = 11 modes x 12 families, 7zz 23.01 + 25.01 + ours row-for-row): the forges that started the round measured FALSE faces (the runner's `forge(base, 0, 0, ..)` hit coder 0 of every chain — for the bcj/bcj2/`-m0=delta` chains 7zz stores LZMA2/LZMA first, so the "bcj props" rows were LZMA2-face artifacts); re-cut with per-family forge indexes (`CI={"bcj":1,"bcj2":3,"delta":1}`). The measured band: Copy/Deflate/Deflate64/BZip2/Swap2/Swap4 = any NON-empty blob foreign; **Delta = exactly one byte, ANY value** (the byte IS the distance — a foreign distance rows a CRC divergence at parity, the r14-era >=0x29 gate rode the LZMA2 face and mislabeled delta forges, /tmp/e19/dds_*); LZMA2 = one byte with the >=0x29 dict refusal; PPMd = the 5-byte rec + order<=64; LZMA = absent/1-4 refuse, 5+ rides the decoder's own verdict; **BCJ = absent/empty ONLY** — both 7zz builds refuse every non-empty record including the well-formed 4-byte offset (the round-17 {0-or-4} band's accept leg was an artifact; measured on the real `-m0=bcj -m1=lzma2` chain + value sweeps offset0/8/16/max, UNSUP row-for-row); **BCJ2 = absent/empty ONLY** on the mixer record too (the 2-byte `01 2b` leg rode a wrong row and diverged ours-CRC/HDR vs 7zz-UNSUP); AES = the exact b0 salt/iv record with cycles<=24. Landed: `dispatch_props_are_foreign` (dispatch.rs) at `coder_for`'s head + the plan heads + decode_folder's AES pre-arm mirror. `table19.out` = **8 residual rows = the receipted standing only** (lzma nine/twenty W7-tail per D64; aes absent/empty/one = the r16 no-password PW-class face). **R6** (the full-size garbage member): the streamed walk's LZMA2 branch fanned its fragments into the member spans BEFORE the final-stage tail ran — the tail code now routes the LZ prefix through the folder's tail coders and fans only the final stage's real output; the bzip2-forged-tail repro now writes NOTHING exactly like 7zz (f0 absent, rc=1, all other members byte-identical). **R7** (the filter-in-LZMA2-slot drop): the streamed walk gained the no-LZ-stage branch — the pack runs through the whole-buffer transform stack and the final stage's output delivers to the member spans; the declared-size contradiction refuses after (the bcj-in-lzma2-slot repro now lands f2 at 28426 bytes = 7zz's delivered prefix, byte-equal). **R8** (the BCJ2 mirror): the partial-output API `decode_bcj2_folder_with_prefix` (the mixer's read-to-end bytes ride the error face instead of decode_4streams' discard), fanned by the extract plan's short-delivery trim; the BCJ2 props forges (1/2/4/9-byte mixer records) deliver per parity. **The residual** (receipted): the sub-coder-copy-slot forge's member stays dropped — 7zz's BCJ2 mixer streams lazily (the 540 delivered before its first rc fetch) while lzma-rust2 0.26's Bcj2Reader range-inits eagerly on the first read and refuses upfront; closing it = an upstream mixer streaming change, out of this round's lane. Fixtures committed: `r19_props_blob_on_copy.7z` `r19_swap2_props.7z` `r19_lzma2_props_0x33.7z` `r19_delta_byte_0x33.7z` `r19_bcj_four0.7z` `r19_bcj2_mixer_two.7z` `r19_bcj_empty.7z` (the real 7zz bcj chain = the accept face). Battery rows `r19_props_band_arms_match_measured_table` + `r19_delta_value_props_crc_parity` + `r19_bcj_chain_no_props_decodes` (layer8); layer2's lzma/delta dispatch units build canonical metas (the no-props convenience form = the r19 UNSUP face). The CLI `-mf=BCJ2` write gap = the documented feature-gaps decision (the B1 write path = the builder only, the sonnet's own note). Battery see the landing note; standing surfaces re-verified on the lane. | **SURVIVED** |
| D68 (round-20, the eight-class board) | the AES bit-arithmetic band + the cycles/wording faces land; the PPMd width+value table closes at the measured classes; the BCJ2 span-clip + bzip2 partial arms land; the LZMA2 control extent and the lazy-mixer partials carry as receipted upstream residuals | The sonnet's eight classes (report `/tmp/sonnet-out/round19-rebreak.md`, scratch `/tmp/e19`, the repo-resident sweep = `scripts/r20_sweeps.py`): **C1 (AES arithmetic)** — the band's length law moved to the measured bit arithmetic `salt = ((b0>>7)&1) + (b1>>4)`, `iv = ((b0>>6)&1) + (b1&0x0f)`, `len == 2+salt+iv` (the nibbles count even when their surface bit is clear; the r19 band's per-flag nibble gate rode the spec word, not the builds) and NO-flag b0 = length-only-1 with the cycles band: order-first (cycles > 24 refuses AFTER the no-flag face, both builds' measured sequence; the 0x23/len-1 rows = the wrong-password class on 7zz), then >24 = Unsupported (moved to `dispatch_props_are_foreign` so the password face cannot be stolen by the ciphertext-CRC class; the AesDecryptCoder keeps the >24 refusal too). **Measured**: the repo sweep aes = the 0x40-family / 0xC0-family / cycles faces at parity row-for-row (7zz 23.01 = 25.01 everywhere); the no-flag 0x03-family long-blob rows refuse at ours' CONTAINER PARSE (`invalid header`) where 7zz rides the decode face = the parse-order residual (the parse band consult needs the same upstream = receipted). **C2 (AES empty/absent wording)** — `AesDecryptCoder` derives 7zz's zero-init record on an unpresentable blob (the wrong-password verdict rides the flow; the "invalid AES properties length" wording gone) and the cycles band keeps the Unsupported class. **C3 (PPMd value half)** — the band = width < 5 only (the r19 `len != 5` over-refusal dropped: 7zz accepts EVERY ≥5 record incl. 6/8/13/21) and `from_props` refuses order<2 / mem<2^11 / mem==u32::MAX / all-zero in 7zz's Unsupported class; the 75 partial-output size rows stay the rc-decode synthesis face (7zz Data Error vs ours CRC at the same rc = the backend wording residual, receipted). **C4 (BCJ2 sub-streams)** — the member-overrun face closed (the streamed `extract_substream_slot`'s BCJ2 prefix clips to the member span via `decode_bcj2_folder_with_prefix`; b.bin got the whole folder's 28490 bytes before, its own 2500 after); the s2/s3/s0 partial-members stay the lazy-mixer residual (7zz streams mixer bytes until the first range fetch; lzma-rust2 0.26 range-inits eagerly = the same upstream note as the r19 copy-slot row). **C5 (filter-slot non-LZ forges)** — verified at parity on the r19-fixed head (the sparclz tail-swaps: the LZMA-stage garbage member gone, 7zz file-set parity row-for-row; the sonnet's rows ran the pre-r19 binary). **C6 (LZMA2 controls 0xE1–0xFF)** — HELED BACK: the landed extent guard (`unpacked > dict` then `> declared-output remaining`) refused valid caller-bound-cut faces (r10_c4) and the window_shapes dict=4096/len=5000 rows (unpacked MAY exceed dict on valid streams) → reverted; the 0xE1 face stays ours-accepts-then-CRC vs 7zz Data Error = upstream decode-lane residual behind the lazy-rc/mixer family. The cycles test re-pinned (`aes_kdf...` = the Unsupported match) and the sweep harness lands in-repo (`scripts/r20_sweeps.py`; ctrl rows 0/9, swap 0/4, bz2 rows block-framing parity 23/30 → the mid-block-token rows = the backend residual). **C7 (non-LZMA single-coder partials)** — the bzip2 salvage arm lands (`run_whole_plan_salvage` calls `bzip2::decode_fragments` with the member folds: the block-framing partials deliver, 7zz's Data Error rides after); the PPMd/Deflate rows = whole-buffer backends = the partial-output residual (same synthesis face as C3). **C8 (pristine AES+BCJ2)** — the BCJ2 route resolves 7zz's four pack-level 7zAES ciphers under a password (`decode_bcj2_folder_with_prefix(.., password)`; `decode_folder_with_password` routes the shape with the password; the swap decrypts INSIDE the bond graph) — `repro_aes_bcj2_pristine.7z` = `Everything is Ok` under the correct password (ours rc 1 before). **Standing surfaces** (re-run on this lane): pristine 130 = `bad rows 0`, dictcraft = 18/0, comp16 = 960/0, a1 (K1) = 144/0. **Battery = 354 passed / 0 failed / 2 ignored** (`cargo test --lib`, the 354 set includes the re-pinned rows); fmt + clippy `-D warnings` clean (7zippy + lazippier). The residuals ledger = 6 rows: (1) the AES parse-order face, (2) the C3/C7 partial-output synthesis, (4) the lazy-rc mixer family (r19 copy-slot + r20 s2/s3/s0), (6) the LZMA2 0xE1 face — all named with the upstream mechanism in-receipt. | **SURVIVED** with named residuals |
| D69 (round-21, the five-class board) | the AES flag-set/cycles ordering and the PPMd ceiling land at dispatch; the BCJ2 member-relative trim closes the flip-s1 overrun; the LZMA2 0xE1 extent face is decided by measurement (receipt, upstream); the chain-forge face verified at parity | The sonnet's five classes (report `/tmp/sonnet-out/round20-rebreak.md`, scratch `/tmp/e20` re-crafted on this box, the r21 inline harnesses + `scripts/r20_sweeps.py`): **N1 (AES cycles-0x3f-with-flags)** — `dispatch_props_are_foreign` keeps ONLY the no-flag face (`b0&0xC0==0 → len==1`) and the salt/iv bit arithmetic; the cycles>24 band moved INTO `AesDecryptCoder::decode_aes_props` so the flag-set extent check runs FIRST per 7zz's measured ordering (the bare 0x3f agrees both engines). **Measured**: the flag/cycles table (b0 {0x7f,0xbf,0x3f,0x23} x b1 {0,1,0x0f,0xf0,0xa5} x len {1,2,2+salt+iv,60}) = 80/80 refusal-parity vs {23.01 + 25.01} on the rebuilt binary. **N2 (PPMd ceiling)** — `from_props` lands the ceiling next to the floor as ONE band: `!(2..=64).contains(&order) || !(1<<11..=0xFFFFFFDB).contains(&mem_size)` (+ all-zero) → `unsupported_method([3,4,1])`; mem 0xFFFFFFDB and below rides the rc decode face (7zz Data Error vs ours PW = the receipted C3 residual, 3 rows). **Measured**: the e20 n2 table re-run 10/10 refusal-parity; the ceiling table 48/51 with the 3 = C3-face rows. **N3 (BCJ2 flip-s1 overrun)** — root cause = the r20 span-clip called `trim_to_delivered` on the ABSOLUTE stream end while the member fd is member-relative (b.bin zero-extended to 28490): `src/read.rs` clips `delivered = delivered_end.saturating_sub(offset).min(size)` (the CLI x-path rides `extract_delivered`). **Measured**: `repro_bcj2_flip_s1.7z` = ours 25990/2500/1612/0 == 7zz 25990/2500/1612/0 (exact file-shape parity; rc keeps the standing ours=1 wording receipt); the 16-row s1 flip band = same shape. **N4 (chain LZMA-slot forges)** — verified at parity, NO code: the r19 chain-walk fix already delivers 7zz's file-sets (bcj/sparc/arm/ppc x lzma→deflate/bzip2, solid+nosolid = 16/16 identical); the sonnet's run rode the pre-r19 binary. **N5/N6 (non-LZMA partial synthesis + BCJ2 walk parity)** — NOT landed, receipted: the flips.py 74-row class and the id_copy_np sub-stream (7zz delivers all members rc-error, ours e.empty-only; flips s2/s3 keep 7zz's first-two + partial c.x86) = the C3/C7 whole-buffer-synthesis + lazy-rc-mixer upstream family carried from D67/D68 (the walk can only trim what the rc writes). **N7 (LZMA2 0xE1-0xFF first controls) DECIDED by measurement** — both builds land Data/Error on E1..FF first-controls while ours accepts (`r20_sweeps ctrl`: 0xE1/0xE2 diverge, 0xE0 agrees); the first-chunk guard probe BREAKS valid faces (`window_shapes` and the r10-c4 bound-cut row — the writer's unpack-high-bit controls + the uncompressed-resume 0x01 start) → guard REVERTED (file restored pre-round-21; lazippier clippy-clean + `window_shapes` 5/0) and the decision rides the rc-pipeline input-metering rule — the same upstream lane as the lazy-rc mixer. **Standing surfaces run MYSELF on this lane**: pristine 130 = `bad rows 0`, dictcraft = 18/0, comp16 = 960/0, a1 = 144/0; `r20_sweeps all`: swap 4/0 clean; aes 236/240 = the D68 parse-order face, stash-verified IDENTICAL on the pre-edit binary (not a round-21 regression), ppmd 1/10 (w8 open-face), ctrl 2/9 (0xE1/0xE2 = the N7 residual above), bz2 5-8/30 content-nondeterministic (the os.urandom tail shifts the corrupted block windows; same shape on main) = the C3/C7 carry. **Battery 354 passed / 0 failed / 2 ignored** (re-run after the clippy pass); fmt clean; clippy `-D warnings` clean both crates (2 fix-ups: the unused cycles var dropped, the floor/ceiling folded into the RangeInclusive bands). | **N1/N2/N3 CLOSED + N4 verified-no-code + N5/N6/N7 SURVIVED with the named residuals** |
| D70 (round-22, the four-class board) | the AES cycles band lands with the 0x3f no-KDF carve and the pair-route remap stop; the LZMA1 chain consults its tail coders (the r19 law rides LZMA1); the BCJ2 stage salvage streams 7zz's partial members; the LZMA2 chunk meter rides the folder-declared output as deliver-then-refuse | The sonnet's four classes (report `/tmp/sonnet-out/round21-rebreak.md` = study PR #174, scratch `/tmp/e21` with a2/p1/b1c/c1/pr + the repro_*.7z set, run on the lane with `lib.py` OURS re-pinned to this tree): **B1 (AES flag-set/cycles 25..0x3e, 912 rows)** — re-cut: the cycles band lives in `AesDecryptCoder::decode_aes_props` and DID fire on the fit-shape rows, but the pair route's F5 class-switch (`read.rs` `write_aes_lzma2_pair_fragments`) `map_err(|_| data_err())` swallowed the `UnsupportedMethod` into the Data-Error wording; `AesProperties::parse`'s zero-init fallback (round-20 C2) swallowed the cycles check on the parse-fail shapes. Landed: the blanket remap keeps `UnsupportedMethod` passages; `decode_aes_props` refuses cycles 25..0x3e in 7zz's class and CARVES 0x3f as the no-KDF mode (measured: both builds ride the decrypt face on the flagged 0x3f rows — the 2^63 KDF is unreachable, the zero-iteration derivation lands the same wrong-flow class without the DoS rounds; the L3-DoS band keeps its rows), the r20 default-key face untouched for the absent/empty records. **Measured**: the a2 grid = 916 divergent rows → **2** (both the c≤24 wrong-key 3126-byte garbage-decode partial class = the receipted C3 carry; `repro_aes_flag_cycles25.7z` = UNSUP both engines + ours). **B2 (filter+LZMA1 chains, 24 rows)** — the r17/LZMA2 walker consult never rode LZMA1's chain arm: `read.rs`'s LZMA1 lane fanned the rc-stage output straight into the member spans BEFORE any tail-coder consult (the `ppc_lzma` slot-1→deflate scalpel wrote m1/m2 garbage; 7zz wrote none). Landed: the LZMA1 arm mirrors the r19 R6/R7 shape — the tail coders consult `coder_for` and run `decode_owned` on the stage output first (a refusing tail delivers nothing), then the final-stage bytes fan. **Measured**: `repro_n4_lzma_slot_deflate.7z` = ours [6500] == 7zz [6500] with the same refusal class; the c1 sweep's ours-writes-MORE rows = 24 → 0 (the residual rows = word-only artifacts: ours file-sets = 7zz's at rc parity, ours' wording class `-` vs 7zz's `DATA`, the standing stall). **B3 (BCJ2 flip-walk under-delivery, 816/1108)** — the dedicated graph route resolved the branch feeds with whole-buffer LZ decoders: a corrupt pack refused the stage BEFORE the mixer ran, the r19 partial stash stayed empty. Landed: the stage salvage (`src/pipeline/bcj2_folder.rs` `salvage_stage_prefix`) — the LZ stages catch their data-face refusal, stream the decoded prefix (`decode_lzma2_fragments_metered` / `decode_lzma1_fragments`) into the feed, stash the first stage error, and the mixer still runs (its partial members fan per the r19 R8), the stage error wins the face. **Measured**: `/tmp/e21/b1c.py` = solid 352 bad 257 → **0**, nosolid 756 bad 559 → **0** (1108/1108 member-table + rc parity, the OVER-RUN half already closed). **B4 (LZMA2 0xE1+ accepted rc=0, 22 rows)** — the r19/r21 first-chunk guard burned twice on valid faces; the measured law (both builds, `/tmp/r22chk` plain + the ctrl lane + b1c): 7zz DECODES the inflated chunk against the dest limit, delivers the produced bytes, and refuses with Data Error when the pack run ends short of the chunk's declared target — NOT a pre-decode refusal. Landed: the LZMA2 walk threads a `folder_out` meter (the `folder_declared` API for the bounded route; the r10 F1(b) cut stays silent): a chunk whose `full_target > folder_out` decodes clamped and refuses AFTER (`Data Error: corrupted LZMA2 chunk — chunk output exceeds the folder's declared output`). **Measured**: `repro_n7_e1.7z` = ours rc1-delivered == 7zz rc2-delivered; the plain-lane E1/E2 flips = s.bin 3700 == 7zz both builds; `r20_sweeps` ctrl 9/9 (was 2 divergent), swap 4/4. **N2 the PPMd ceiling SURVIVED** (p1 179 rows: the 64/65 + mem-limit edges both-builds clean; the 12 = the receipted C3/C7 carry). **Standing-DL rides `zfleet probe`** (per the round-22 mission amendment: the harness replaces the hand-run rows; the disproof lane detached onto the round-22 head): the pre-landing baseline = db76295 receipt `zfleet-DL-db76295-1797241347` at **a4_compound 1760/2894 bad**; the post-fix probe = receipt `/tmp/fleet-tools/DL/zfleet-DL-afec0a8-1797243875.jsonl` digest `d800b1ac9cf8634c` (build afec0a8, release): pristine130 0, comp16 0, props300 0, fork 0, **a4_compound 1760/2894 = the B1-B4 attributable delta 0** — the row's 1760 = the wording-class family since D65 (every ROW flags `WORD`/`CRCTAIL` at EQUAL rc + EQUAL file counts: ours' error wording lacks 7zz's `UNSUP,DATA` hooks on the unk-ID/props forges — the r16-era standing face the compound corpus exercises, none of the four B-classes), so the honest close = the four classes measured on their own grids above + the compound corpus untouched row-for-row (no regressions). Battery `cargo test --lib` = **354 passed / 0 failed / 2 ignored** (the post-fix re-run, 21:24 lane); lazippier `window_shapes` + lib battery green (the meter never broke the r10-c4 bound-cut faces); fmt + clippy `-D warnings` clean both crates. **the exh/comp16 supersede**:The find's full-battery receipt (`20d9881ea8a98877`, exh 267/215/255 + comp16 592) rode the MID-CHECKOUT lane build at 3b28552 (the pre-round-22+tmux tree) — the clean exh+comp16 re-run at the SAME 66e3f8d build = receipt `zfleet-DL-66e3f8d-1797251153.jsonl` digest `c36b7e20fdba7128`: exh_lzma 0 / exh_lzma2 0 / exh_delta 0 / comp16 0 — the r23-inventory find dissolves; no permissiveness delta from the B1-B4 fixes. | D71 (round-23, PASS #19's ladder: the deflate hang lands; N1's wording close, N3/N2/PpMd root-caused with deferrals) | the untriaged deflate last-byte hang is fixed at the vendored gzippy; the streamed LZMA2 walk rides the bounded rc; the walk's header-exhaustion refusals carry 7zz's Data Error wording; the N1 uncompressed residual row gates at parity; N3's over-delivery = root-caused at the read.rs replay-shape (deferred); the N2 residual + the PPMd value face = receipted with deferrals | PASS #19 (the round-22 re-break, PR #179 banked on main, report `/tmp/sonnet-out/round22-rebreak.md`, scratch `/tmp/r22x`). **The deflate hang** — root cause measured on this box (`strace -c`: the spawned decode worker at 100% CPU inside `decode_huffman_cf`'s fastloop while main joins on a futex; perf instruments + the call-ordinal probes: the input-exhausted corrupt tail keeps the libdeflate-style loops referencing fabricated zero bits per-symbol forever — the shipped block-level `blocks_after_input_end` guard never fires because the block never ends; the per-rung output ladder in `decompress_raw_bytes` retries the unbounded decode 18 doublings to the 2 GiB cap, >18 min CPU on the 5-byte repro). Fix = vendored `vendor/gzippy-1.1-r23` (registry tree `f7ece07...` + `EXHAUSTED_SYMBOL_BUDGET`=1024 in the three hot loops, `VENDORED.md` carries the provenance + the upstream-PR pending note; `gzippy = { path = ... }` rides Cargo.toml). **Measured**: `lastbyte.py` = the 12-row deflate axis drops the 5 rc-124 rows to instant rows (t rc=1 in 4 ms; 7zz rc=2 + [8000] file both builds: the delivery half of the row = the flat-route deliver-with-error family, deferred with the deferral); lzma/lzma2/bzip2 axes 12/12. **N1's carry (the r22 wording residual)** — the walk's header/payload-exhaustion `Truncated` sites now refuse in the LZMA2:0/1/2 "corrupted input data" family (the l2c `u100+lzma-trunc` row: ours `(True, 'DATA', [100])` == both 7zz builds exact); the r22 probe test names (`truncated_uncompressed_chunk_refuses_in_pack_exhausted_class`, `truncated_real_stream_refuses_in_pack_exhausted_class`) pin the face. **The streamed-walk rc surface = tried and REVERTED**: the bounded fan-out rc swap (`decode_7z_streaming_declared` walking `FANOUT`) re-opens the r10 C2 accept-row class (`r10_c2_s1_accept_row_refuses` canon = 353 pass / 1 fail at the first gate run); the walk-level N3-face (the native padded rc's `CHUNK_PAD` zero-fill fabricating output past a forged chunk's real packed bytes) rides the r24 slate together with the read.rs replay-clip as one move; the lazippier canon = 95/0/1 green on the reverted tree. **N3 (the 0xE1/E2 declared-output-edge over-delivery, rc-equal)** — root-caused via the `XZIPPY_TRACE_CHUNKHEAD` instrument: ours' streamed extract walks replay in three shapes (the fragment fold walks the folder total and refuses at the forged chunk correctly; the per-member/target replay walks continue past the refusal and the fan writes up to the member's declared span cap) — n4_e1.7z: ours t.txt=90,000 vs 7zz 46,608 both builds rc=2, the 43,392 extra byte-identical to the source. The fix surface = the read.rs replay-clip (deliver only up to the failing chunk's boundary like 7zz's extract), an architecture-shape change beyond this window; the tracer's three probes retire. **N2 residual** — the b3 sweep on the stage-fixed build: solid 640/640 clean; nosolid 8/1376 rows remain (s6/s12 off-23 lzma rows, s3 off-3005 lzma2 row: ours rc=0 vs both 7zz rc=2, delivery parity intact) + the two repros (`b3_s3rc.7z`,`b3_s2jump.7z`) rc=0 vs rc=2 — 7zz's per-lane LZMA refuses where the lzma-rust2 Bcj2Reader's own end check passes; receipted on lzma-rust2's lane. **PPMd last-byte 3/12** — the boundary `code == 0` rule PROVEN at the probe binary (the pristine sentinel `pos=3653 pack=3653 code=0 (accept)`; the 9/9 flip rows rc-parity vs both 7zz builds on the probe fixture) and REVERTED: activating it flips the flat-route class from 3 rc-div rows to 12 delivery-div rows (ours [] vs 7zz [8000] on every row — the flat route cannot deliver-with-error without a new sibling API (`decode_partial`); the r10 C3 family on a codec we never streamed-routed). The `range_code_at_end` probe hook stays in pippyzippy with the receipt doc. **N4 + the AES-slot face** — verified at parity NO code: the bcj_delta_lzma middle-slot deflate forge (solid/nosolid x props kept/dropped = 4/4 MATCH: UNSUP + [] vs both builds); c1n.py's AES-slot rows = the standing intentional-difference class (the r22 report's own note: ours continues on a missing-password prompt). **Suites**: a2.py 2096 rows div **1** (the c≤24 wrong-key 3126-byte garbage-partial class = the receipted D70 carry down from 2); c1n.py 796/275 = the standing class; l2c.py = 0 divergences incl. the u-wording row; `lastbyte.py` = lzma 12/12, lzma2 12/12, bzip2 12/12, ppmd 9/3 (the standing), deflate 7/5 (the standing delivery family, hang closed). |
| D72 (round-23, the standing-DL receipt + the round-22 NOTES final cite) | the harness-run standing rows the landing cites, on the merged main round-23 head; the round-22 NOTES digests ride within arm's reach | `scripts/fleet/zfleet probe --rows pristine130,comp16,props300,fork,a4_compound` on the disproof lane re-detached to a2815b0 (the probe builds the release there itself): pristine130 / comp16 / props300 / fork = **0-div**; a4_compound = **[23, 3, 3, 1760]** — the 1760 = the D65 wording standing, at parity with the round-22 close metric (the honest B1-B4 number the mission named). Receipt `/tmp/fleet-tools/DL/zfleet-DL-a2815b0-1797261987.jsonl`, digest `99b2476b700c3820`, binary identity per Absolute Rule 6 rides the receipt line. `binary_path` = `/home/termag/termag/projects/7zippy-disproof/target/release/7zippy` (the release build the probe drove, 1,726,624 B), `binary_sha256` = `ed77b4b411c9a3a1cfbc7037529edb223d68665ac777c790cb364a7a65aec2e2` (the receipt's own header predates the v5 wheel's binary-identity field — the tool = the repo copy = byte-identical to the /tmp/fleet-tools wheel, first 20 lines diff-verified — so the identity rides this row per rule 6; **the round-22 NOTES final cite** = the retract/found digests ride one line: the confirm probe `52bfd7b08995f354` (52-row exhaustive battery at the clean 66e3f8d build) + the actual exh confirmation `4cf1ce887dca7cc7` (exh_lzma 0 / exh_lzma2 0 / exh_delta 0 / comp16 0 at 66e3f8d) + the supersede receipt `c36b7e20fdba7128` (the D70 row), together = the transient dirty-binary window's closure — no r23-inventory artifact survived the re-run). | **STANDING** |
| D73 (round-24 (a), the arm64 chain class — measured close, fix slated) | the slot-0 foreign-ID chain family's residual = a delivery-order gap, not a missing class: 7zz delivers every healthy member's span (and a partial forged-member head) BEFORE its UNSUP/DATA refusal; ours refuses UNSUP-empty | Post-#190 c1n rerun (796 rows / 275 bad, the lane at 9372df9+): `arm64_l2` = 61 rows, 44 file-set divergences, all slot-0 forges. Both 7zz builds row-for-row identical in every row (no triangles). The measured reference rule: nosolid forged-member folder = no bytes from the forged folder, the untouched LZMA2 members still land ([7300, 6800] under UNSUP); `delta`/`copy` noprops forges decode a partial head (6670) that lands under DATA ([6670, 7300, 6800]); solid copy/delta/swap4 = a partial head [9941] under DATA; graph-breaking forges (deflate/deflate64 noprops) = [] under DATA. Ours = UNSUP + [] across the family (the round-17 K1 unsupported-method ride refuses before delivery); the older arm (non-64) family = 6 fs-diff rows, the other chains 5-6 each, same face. 17-27 word-only rows per chain (the rc+files-parity '-' face) = the round-16/17 wording-family close, still open at the class site. **Receipted, fix slated with the file lists**: the UnsupportedMethod-class plan failure needs the r10-C3 delivery-order shape — the healthy spans fan BEFORE the refusal (the K1/K2 naming ride keeps the class word; the forged member's own span stays empty). The 17-27 word-only rows join the same land as the class-word close. c1n file rows ride /tmp/r22x/c1n_r24.out (the arm64 61-row block quoted above); the pass-20's 9941 numbers = these rows verbatim. | **MEASURED, FIX SLATED** |
| D74 (round-24 (d), the N4 bcj_delta_lzma family — the note-or-fix disposition receipt) | the pass-20 sonnet flag (2 deflate/deflate64 slot-1 + 5 AES-slot rows) re-measures on the post-#193 lane as a 36-row family split: **11 rc/file-set divergences** (the deflate/deflate64 no-LZ rows: the slot0 over-delivery faces ours=[m1,m2,m3] vs 7zz-' [] solid and [m2,m3] nosolid; the slot-1 1-byte-member rows ours-' []-deflate / '-deflate64 vs 7zz-[1]; the 5 AES-slot rows: 7zz PW-empty vs ours rc-class '-' with the healthy spans) and **20 wording-only rows** (the rc+files match; the '-'/'CRC' vs 'DATA'/'PW' face); 5 rows fell three-engine-equal clean | The fresh probe = /tmp/r24a/p10.py on the craft `7zz -m0=bcj -m1=delta:2 -m2=lzma:d=32k {m1,m2,m3}`, both solid + nosolid, keeps + noprops, the three-engine rows side-by-side; both 7zz builds row-for-row identical. **Dispositions** (the note's own law per the class receipts): (1) the 8 deflate/deflate64 rc/fs rows = the no-LZ partial-synthesis family (the round-19 R7/R8 land covered the copy-slot + the bzip/deflate whole-buffer faces; the deflate-stage 1-byte partial [the 7zz `LZMA1:SUB` recovery] + the over-deliver face = the r19-R7 + #190's receipted decoder-level carry — no new code this round); (2) the 5 AES-slot rows = the no-password AES-slot family (the round-20/22 AES slate: 7zz's no-password runs refuse empty + PW; ours delivers the healthy spans' rc-class face — the same rows the r24(a) arm64 family carries, the AES-slate's own landing); (3) the 24 wording rows = the round-16/17 wording-family close. Standing verification: `scripts/r24d4_n4_receipt.py` re-runs all 36 fresh. | **RECEIPTED (no code, the families carry)** |
