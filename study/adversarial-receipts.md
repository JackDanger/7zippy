# Adversarial audit of the four 2026-12-09 fix-round receipts

**Scope:** only the four receipts named below, audited adversarially against
their own cited raw data and reproduced on this box. Rule (owner's): only
commands actually run are reported; every verdict line names the command or
file it comes from. Checked-without-finding items are receipted too.

- lazippy `study/decode-stepset-adoption.md` (merged as PR #25, tree `4b01e92`;
  perf commit `b7af8f8`, receipt commit `310701c`)
- pippyzippy `study/slice-guarded-decoder.md` (merged as PR #3, tree `adcb926`)
- xzippy (local dir `../lazippier`, former name) `study/decode-fanout.md`
  (merged as PR #22, tree `1dbad92`, receipt commit `5b5a0f8`)
- lockzippy `study/confidence-audit-lockzippy.md` §grid3 (merged as PR #5,
  tree `e238b60`, receipt commit `2420a17`, instrument `58abccb`)

Sibling trees were fetched fresh from github.com/JackDanger (`git clone` into
`/tmp/audit-sibs/`) — the local `../pippyzippy`, `../lockzippy` copies are
checkout_siblings.sh artifacts with `.git` removed; the merged-tree claims
below are against the fresh clones.

**Box state during this audit (discloses every measurement below):** aarch64
Neoverse-V1 (`part 0xd40`, 4 cgroup CPUs), the same box the receipts ran on.
The box was NEVER quiet: loadavg 1-min stayed 12.5–29 during every repro run
(fleet co-tenants), the fleet lock protocol is wedged (`/tmp/jz-fleet/bench.lock`
currently exists as a regular empty file, mtime 2026-12-09 11:24 — the
mkdir-dir convention `scripts/grid_receipt.sh` uses cannot acquire it, and I
did not remove a co-tenant's file). So the reproduce legs are
contended-box measurements, each disclosed with its loadavg; they reproduce
directions and target thresholds, not, in general, the receipts' printed
medians. This matters: the receipts' own "box wobble" caveat is the single
most-burdened claim in this family — see C3.

## A. Raw-log provenance

| receipt | cited raw data | exists in merged tree? | recompute from it |
|---|---|---|---|
| lazippy #25 | **none cited** — the GRID table (171.95/166.68 … 0.975/1.107) cites no log; `find ../lazippy/study -name raw` → not present | ✗ (nothing to exist) | impossible from the tree |
| pippyzippy #3 | grid table cites `/tmp/jz-fleet/slice-guarded-grid-final.log` (+ `-focus.log`) | ✗ not committed (only `study/*.md` in the repo; the log lives in /tmp) | ✓ |
| xzippy #22 | §4 walls cite `scripts/fanout_bench.py` → `/tmp/xz-fanout-grid.csv`; §3 density cites `scripts/fanout_chunk_census.py` | ✗ not committed as logs (scriptable: corpus still at `/tmp/xz-audit-streams`, mtime Dec 8 21:03; CSV Dec 9 04:55) | ✓ |
| lockzippy #5 | `study/raw/lockzippy-grid3-pass{1,2}.log` | ✓ both committed (PR #5 files; `study/raw/` exists only in this crate of the four) | ✓ (3 prose numbers off, E1/E2/E3) |

**Recomputes run:**

1. **lockzippy (committed logs).** `cat study/raw/lockzippy-grid3-pass{1,2}.log`:
   cbc-enc `ours-hot` median 11.93 / 11.92 ms, `openssl` 11.62 / 11.62 ms,
   ours min 11.87 / 11.85 — the receipt's headline medians recompute exactly.
   The `margin-vs-ours-hot` table re-derives: ratios 1.0267/1.0258 ("1.026-1.027" ✓),
   mbedTLS ×1.452/1.449 ("1.44-1.46" ✓). Findings: (a) the prose band "openssl
   min 11.48-11.56" — the logs read 11.53 / 11.56; **11.48 appears in no cited
   log** (E2); (b) "two passes at loadavg 1.15-2.08" — pass headers read
   1.66 / 2.08; **no log line reads 1.15** (E3); (c) the GB/s figures
   (ours-hot "1.406-1.415", openssl "1.437-1.446") recompute only by mixing
   bases without labels: 1.406 = 16777216 B/11.93 ms (median), 1.415 =
   …/11.85 ms (min), 1.437 = grid2 pass1 median 11.67 ms, 1.446 = grid2 pass2
   11.60 ms (verified `python3 -c` above) — traceable but under-documented,
   recorded as a note, not an erratum.
2. **pippyzippy (cited /tmp log).** `cat /tmp/jz-fleet/slice-guarded-grid-final.log`:
   the receipt's 19-row grid table is **byte-identical** to the log (checked
   row-for-row: e.g. `fixture-zeros-1024k … c 17.7, turbo 16.9, rust14 19.1,
   rust15 19.1, ours 13.5, 0.767, 0.802`), geomeans 0.945 / 0.917 ✓; the
   focus table matches `slice-guarded-focus.log` ✓. BUT: deps/box evidence
   absent — the log carries no timestamp, no loadavg, no lock receipt, and it
   compiles sibling code from `/home/termag/termag/projects/ppmd-port`, which
   is not in the merged tree; and /tmp is where provenance goes to die. The
   receipt's grid is currently unfetchable by any repo reader (E1).
3. **xzippy (cited /tmp CSV + live census).**
   `python3 scripts/fanout_chunk_census.py /tmp/xz-audit-streams`: 16/16
   streams validate; sum = **747 chunks / 16 dict-reset groups / 726
   state-continuation chunks** — §3's table re-walks byte-for-byte to the
   receipt, width = 1 per stream ✓. From the CSV:
   `python3 (medians per window/stream)` → per-row `ours/t1` medians match the
   receipt's 16+16 table exactly; geomeans **0.8065 (W1) / 0.8011 (W2)**
   ("0.807 / 0.801" ✓); `ours/t1 < 1.00` on **32/32** rows ✓; 7zz
   `t4/t1` range **0.998–1.034** W1 / 0.969–1.029 W2 (receipt: "0.998–1.034
   (window 1)" ✓; the xzippy STATUS row's "0.969–1.034" is the two-window
   union ✓). Writer-block demo rows 0.80/0.35/0.35 t4/t1 ✓ (photo/x-ray/
   shape-lit).
4. **lazippy (no logs).** Nothing recomputable; provenance rests on the
   criterion run below (B) — which cannot recover the receipt's W1/W2
   medians under a contended box.
5. **pippyzippy golden net (§truncation).**
   `python3 count-actions-on tests/golden/truncation_golden_data.rs`: **31
   cells, 29,463 prefix outcomes** (E 23,146 / O 6,167 / I 150). The receipt
   says "31 golden cells ≈ 17k prefixes" — **the 17k does not recompute**
   (E4). The net's ENGINE claim is verified below (sweep passes).

## B. Headline reproductions on this box (all contended, loadavg in each line)

1. **lazippy raw mixed decode, ours vs 7-Zip 25.01 SDK asm leg.**
   Byte-identity gate (the receipt's load-bearing correctness claim):
   `LAZIPPY_AUDIT_BYTES_ONLY=1 LAZIPPY_AUDIT_CORPORA=/tmp/7zippy-corpora/silesia
   lazippy/target/release/build/lazippy/6402c1a250572c0f/out/competitors-6402c1a250572c0f`
   (the `cargo bench --bench competitors --features ffi-anchor` binary run
   directly) → all engines print
   `identity ok` with FNV digests `c6470f7d86537d71` (mixed) /
   `ce55ac1abd2d7285` (text) / `35e3c8b75d532ddb` (fp) — **exactly the
   receipt's three digests** on current-main binaries. ✓✓
   Timing legs (criterion, 10 samples, `taskset -c 2`, log
   `/tmp/adversarial-logs/driver2.log`; note: a first attempt ran the binary
   without `--bench` and only libtest-verified — disclosed and re-run):
   - W1 @ load 16.6: ours_native median **19.625 ms** vs `sevenzip_sdk_c25`
     **17.434 ms** → ours/asm **1.126** (ours slower)
   - W2 @ load 17.8: ours **9.6252 ms** vs asm **10.030 ms** → ours/asm
     **0.960** (ours faster), criterion change bands ±37–50%
   Two windows on the same binaries flip the ours/asm ratio 1.126 → 0.960;
   the receipt's band (0.975–1.107) sits between them but is not reproduced
   by either window, and absolute walls moved ~2× between windows. Verdict:
   the receipt's tie-band claim reproduces as a *wobble* claim (sign
   unstable both directions, exactly the receipt's own §Residual warning)
   but the specific W1/W2 medians are not re-runnable on this box without
   quiet windows; correctness (digests) fully reproduced.
2. **ppmd zeros-1024k, ours vs turbo (reps 15, legs interleaved, taskset -c 2).**
   Command: `env PIPPYZIPPY_FFI_STREAMS=/tmp/jz-fleet/pippy-cases taskset -c 2
   pippyzippy/target/release/build/pippyzippy/c382247220b58f6c/out/competitors-c382247220b58f6c
   --reps 15 --only dec fixture-zeros-1024k` @ load 13.4: ours **22.5 ms** /
   turbo **26.1 ms** / c **27.3 ms** → ours/turbo **0.864**, ours/c **0.826**
   against the
   receipt's 0.802 / 0.767 — both ~8 % apart but decisively under the
   receipt's targets (ours/turbo ≤ 1.00 ✓, ours/C ≤ 1.05 ✓). Target
   reproduced; medians not (contended).
3. **lockzippy cbc-enc, ours-hot vs openssl (two passes, taskset -c 3).**
   Command: `taskset -c 3 … /examples/conf_audit cbc-enc
   /tmp/lockzippy-conf/cbc16m.bin 7` ×2 @ load 13.4-14.3, fleet lock
   **not acquirable** (wedged file, disclosed): pass 1 ours-hot **35.74 ms**
   vs openssl **39.12 ms** (0.914×); pass 2 **44.66** vs **45.31** (0.986×);
   vs the receipt's quiet-box 11.93/11.62 (1.026×). The ×1.40 NO-GO the fix
   round retired stays retired (ours-hot never reads 40 % behind); the
   tie-within-noise direction holds; the ~2.7 % residual itself cannot
   resolve on a contended box (our hot path read faster medians in both of
   my passes, with outsized per-rep spread 22-86 ms). The kdf/cbc-dec rows
   the same legs produce also reproduce ours < openssl (kdf 40.4 vs 43.2 ms;
   cbc-dec in-place 7.8 vs 7.0 ms — openssl wins one cbc-dec rounding under
   this load, which the receipt's quiet-box never saw).

**Entropy note (relevant to C3):** my driver's log also records a
criterion W2 run 7 minutes after W1 with ours dropped 19.6 → 9.6 ms on
identical binaries — a **±50 % absolute swing** from co-tenancy alone, an
order wider than receipt 1's "shared wobble ±5-10 %" framing.

## C. Claim-vs-data

1. **Receipt 1 (lazippy), fp row: 1.107 (W1) → 0.975 (W2)** — a sign flip
   across the two windows. The receipt does NOT hide it: it prints both
   rows, calls the band "honest as measured", and closes with "the tie-band
   flip does not yet rest on a single-window claim". No
   misrepresentation. But its own framing "the box's shared wobble ±5-10 %"
   is narrower than what this box demonstrates (±50 %, B above), and the
   7zippy STATUS bullet compresses the same rows into "0.975–1.107×
   tie-within-wobble **across both windows**" without the caveats. Verdict
   wording leans on the receipt's honesty; the dashboard compresses it away
   (see D3).
2. **Receipt 2 (pippyzippy):** "`ours/turbo` ≤ 1.00 ✅ 0.546-0.974" and
   "`ours/c` ≤ 1.05 ✅ 0.767-0.957" — each recomputes from the cited log
   (max 0.974, max 0.957) ✓; verdict rows supported. The **"17k
   truncation-prefix golden net" does not** — measured 29,463 prefixes
   (understated ~1.7×; likely a draft-era count shipped) → E4.
3. **Receipt 3 (xzippy):** no overreach found — this is the cleanest of the
   four: 32/32 ours-under re-computes from raw CSV; t4/t1 "0.998–1.034
   (window 1)" matches; the NO-GO is dispositioned as measured on the same
   walk that `decode_7z` runs (asserted by the decode size check, which my
   census re-run also validates). One wording slip: "726 of the **731 LZMA
   chunks**" — the census reads 747 chunks total; 731 = 747−16 dict-reset
   heads, of which the 4 `0x02` passthroughs are not LZMA-coded →
   denominator mislabeled (E5; the width-1 verdict itself is unaffected).
4. **Receipt 4 (lockzippy):** medians ✓, ratio ✓, GB/s band ✓ (with the
   median-vs-min caveat above), and the "honest statement" sentence openly
   puts ours ~0.3 ns/block behind hand asm. Residual overreach: the
   standing-summary row prints **"tie-within-noise (1.026-1.027×)"** while
   the audit's own tie band was measured at **0.93-1.01** (same file, listed
   one section below), the receipt's two passes agree to ±0.2 %, and
   min-vs-min reads 2.9 % — i.e. a reproducible ~2.7 % gap the receipt's own
   noise framing does not cover, printed as "tie". The follow-through text
   is honest ("ours is at the band, not under"); the headline word "tie"
   outruns its rows by ~2 points of ratio beyond the audit's own tie band
   definition. (E6.)

## D. 7zippy STATUS.md line 32 dashboard spot-checks (five+, every figure to a log)

| # | dashboard figure | trace result |
|---|---|---|
| D1 | "0.975–1.107× tie-within-wobble across both windows" | matches receipt 1's fp row text (`0.975/1.107` both windows' medians ✓ arithmetic), but no raw log exists behind it — provenance ends at the receipt |
| D2 | "byte identity digests untouched c6470f7d…/ce55ac1a…/35e3c8b7…" | **reproduced by re-running the bytes-only gate on current main** (three exact matches) |
| D3 | "turbo 0.546–0.974, C 0.767–0.957" | recomputes from `slice-guarded-grid-final.log` (6 zeros/seq rows: max 0.974, max 0.957) ✓ |
| D4 | "17k-prefix golden sweep" | **mismatch** — golden file holds 31 cells = **29,463** prefixes (E4, also in the receipt) |
| D5 | "726/731 state-continuation chunks" | 726 ✓ (census re-run); "731 LZMA chunks" mislabeled — 731 is the non-head chunk count and includes 4 uncompressed passthroughs (E5 wording) |
| D6 | "0.801–0.807× of 7zz -mmt=1 on 32/32 rows" | recomputes from `/tmp/xz-fanout-grid.csv`: geomeans 0.8065/0.8011, 32/32 under 1.00 ✓ |
| D7 | "1.406–1.415 GB/s … ≈1 cycle/block residual" | 1.406 = median-derived, 1.415 = min-derived from the committed grid3 logs ✓; ~1 cycle = 0.31 ns/block at 16 B/block ✓ (bases unlabeled) |
| D8 | "flip the ×1.40 NO-GO into the audit's own serial-chain band" | baseline row verified against grid2 pass1/2 logs (openssl 11.67/11.60 ms, 1437/1446 MB/s) ✓ |

Dashboard summary: **7 of 8 figures recompute or re-run exactly**; two
wording errata ride through (D4, D5), all traceable to the receipts the
same PRs merged.

## Errata (annotate in the respective receipts' next edit)

- **E1** — pippyzippy `slice-guarded-decoder.md`: move
  `/tmp/jz-fleet/slice-guarded-grid-final.log` (+ focus log) into
  `study/raw/` with a pass header (timestamp/loadavg/lock state); the
  receipt's only measurement evidence is uncommitted and ephemeral. Same
  gap for xzippy `decode-fanout.md` (`/tmp/xz-fanout-grid.csv` + the census
  output) and lazippy `decode-stepset-adoption.md`, which cites no raw
  output at all (criterion `-save-baseline` files or a printed log should
  be committed).
- **E2** — lockzippy `confidence-audit-lockzippy.md` line "openssl min
  11.48-11.56": the values in `study/raw/lockzippy-grid3-pass{1,2}.log` are
  **11.53 / 11.56**; the 11.48 is not in any cited log.
- **E3** — same receipt: "loadavg 1.15-2.08" — the pass headers read
  **1.66** / 2.08; the 1.15 is not in any cited log.
- **E4** — pippyzippy receipt + 7zippy STATUS: golden sweep holds
  31 cells = **29,463** prefixes ("≈17k" is not the file's size);
  regen/pin the wording or the numbers.
- **E5** — xzippy receipt + 7zippy STATUS: "726 of the 731 LZMA chunks" →
  honest form: 726 state-continuation chunks of 747 total, 731 non-head
  chunks (727 of them LZMA: 15 reset-all heads + 1 props head + 726 minus
  the 4 uncompressed passthroughs).
- **E6** — lockzippy standing-summary row: "tie-within-noise
  (1.026-1.027×)" vs the file's own tie band (0.93-1.01) and passes that
  agree ±0.2 % — call the remaining ~0.3 ns/block what the ledger calls it
  (scheduling slack, reproducibly ~2.7 % slower medians), not "tie".

## Checked, no finding

- lazippy byte-identity digests on current main (three engines' rows
  above): byte-for-byte match to the receipt's claims.
- pippyzippy truncation sweep green on merged main:
  `cargo test --release --test truncation_sweep` → 1 passed, 0 failed
  (131.6 s).
- xzippy fanout density + walls: full recompute clean (A3).
- lockzippy grid3 committed logs = receipt medians (A1) and grid2 baseline
  rows (D8) match exactly.
- Criterion group shape, sample counts, taskset pins, and reproduce-command
  lines in all four receipts match the instruments still in the tree
  (`benches/competitors.rs`, `benches/ffi_anchor.rs` + `scripts/…py`,
  `scripts/grid_receipt.sh`).
- The overlapped adjacent audit (7zippy #92 confidence-round overseer, errata
  #93/#86 already merged) covers different receipts (the 7zippy-family
  confidence round); not a duplicate of this audit.

## Reproduce

```
# A1
cat /tmp/audit-sibs/lockzippy/study/raw/lockzippy-grid3-pass{1,2}.log
# A3 census: git clone JackDanger/lazippier; then
cd lazippier && python3 scripts/fanout_chunk_census.py /tmp/xz-audit-streams
# B1 digests: cd lazippy && LAZIPPY_AUDIT_BYTES_ONLY=1 LAZIPPY_AUDIT_CORPORA=/tmp/7zippy-corpora/silesia \
#    target/release/build/lazippy/*/out/competitors-*
# B1 timing (needs a quiet box for receipt medians; contended runs disclosed above):
#    taskset -c 2 <competitors bench> --bench --save-baseline none 'decode/mixed'
# B2: cd pippyzippy && env PIPPYZIPPY_FFI_STREAMS=/tmp/jz-fleet/pippy-cases \
#    taskset -c 2 <competitors bench> --reps 15 --only dec fixture-zeros-1024k
# B3: taskset -c 3 <conf_audit> cbc-enc /tmp/lockzippy-conf/cbc16m.bin 7   (x2 passes)
# full logs: /tmp/adversarial-logs/driver.log, driver2.log (loadavg per leg)
```

## Verdict

- Receipt-by-receipt: **three hold** (pippyzippy targets, xzippy width-1
  walls, lockzippy serial-chain band) with the wording errata E2-E6 above
  annotated; **lazippy's correctness claims reproduce byte-exactly** but its
  performance band is unreproducible as measured numbers on this box today
  (co-tenancy; no quiet window ever opened) — its own residual paragraph
  says the same thing, and the dashboard bullet should not quote per-window
  cells without that caveat.
- Raw-log discipline: the family's two-pass/committed-log convention is
  real in lockzippy and absent-or-/tmp-only in the other three crates; that
  is the one systemic gap worth a standing rule fix (commit raw logs with
  box-state headers, as lockzippy's `grid_receipt.sh` already does).
