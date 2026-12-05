# ADVERSARIAL_REVIEW.md — sprint-2026-11-30 campaign artifacts (2026-12-04)

Adversarial read of the campaign's own receipts, as a hostile outside
reviewer would run it. Areas: (a) `README.md` + `DECODE_LEDGER.md` of this
directory; (b) `STATUS.md`'s codec table; (c) census methodology
(`scripts/census/run.sh`, `report.py`, `.github/workflows/census.yml`);
(d) fuzz harness coverage (`fuzz/README.md`, `fuzz/fuzz_targets/`); (e) the
encode-route lineage (chunk-parallel framing → fragment queue → budget
coordination); (f) the decode lever ledger (`study/decode-redesign-*.md`).
Every finding cites the claim/receipt it attacks. Statements without a
citation are labeled **observation**. Read-only review: no code touched, no
fuzz campaign was run for this report (the artifact review is from receipts;
the listed reps are NOT re-measured here), no fuzz targets added.

The bar under attack is the campaign goal's literal reading: *at least as
fast as the `7zz` oracle in all cases*, measured on a frozen census that the
receipts claim is live and receipted-closed where the redesign family is
concerned.

---

## R1 — Coverage holes in "matching 7zz in all cases"

**F1. Per-member decode fails the bar on every member of every committed
full census.** The 30-cell rows sit at decode us/best-7zz 1.24–1.58×
(`data/census-v6-final.jsonl`, recomputed; README.md "Census v6" geomean
1.41) and 1.26–1.60× on the latest box receipt (`data/census-v18-postfix-box.jsonl`,
12 per-member rows, geomean 1.37). Not a single committed per-member decode
row in any receipt reaches ≤ 1.0×, and the "redesign family receipted-closed"
ledger (DECODE_LEDGER #1–#12) closes the *instrumented levers*, not this bar:
the receipts themselves state the residual needs "a structural redesign
(multi-symbol table decode)" (STATUS.md:3). Counterfactual a reviewer could
make: *the ledger says the family is closed, but the open case — the per-member
decode wall — is left standing on "residual, structural"; that is an honest
statement, not a blind spot* — with the caveat that the LEDGER's canonical
bounds are wrong (see F29).

**F2. Every decode wall in the census is a `t` wall; `x` byte-exactness and
`x` timing are never measured.** `run.sh:148-156` times `t` only on both
engines; the cross-engine checks (`run.sh:162-166`) are untimed pass/fail.
No census row ever runs `x` on either side, and no receipt contains
`diff -r`/byte-exact evidence (that lives in fixtures + oracle tests only,
e.g. the #46 solid fixture). A reviewer could say: "the receipts claim
decode parity per member, but the measured quantity is decode+CRC-in-process
(`t`), not extract-to-disk, and the interop columns are never timed through
the other engine." Observation-grade: this is a real methodological gap only
if `x` timing is a goal; the corpus rows are otherwise internally consistent.

**F3. All non-LZMA2 codecs carry zero census wall cells.** The census
exercises exactly one coder (LZMA2, `-md=1m`, level 5: `run.sh:35`,
`LEVELS` default "5"). PPMd/BZip2/Deflate/Deflate64/BCJ×6/BCJ2/Delta/AES all
have ✅ Decode/Encode with ⬜ Bench in STATUS.md:9-27 — no per-member wall
row for any of them anywhere, and the fuzz closes (STATUS.md:38-41) are
correctness-only. "In all cases" is receipted for one codec.

**F4. Solid archives: functionally pinned, wall-unmeasured, and the bundle
decode cell compares two different containers.** Solid support is pinned by
a 782-byte fixture + battery (README.md:429-450, #46), but no census receipt
ever times a solid decode/encode at corpus scale, and the thread cell always
compares 7zz's **solid** one-folder bundle (7zz archive 12,440,066 B) against
our **folder-per-file** bundle (12,475,695 B — the AGENTS-documented Phase-1
writer trade-off). The bundled-decode rows (v12 "1.00×", v14 "0.94×",
`data/census-v12-par-extract.jsonl`, `census-v14-par-cell.jsonl`) are
therefore per-engine on different container shapes — a same-archive A/B
never exists even though `run.sh` builds both archives in the same cell
(`multi.7zz.7z` / `multi.us.7z`).

**F5. EncodedHeader (0x17) has Bench ⬜** (STATUS.md:11): the crash-fix
receipt (#46) proves parsing, and a fixture pins it, but no decode-timing or
census cell covers encoded headers. "Matching 7zz in all cases" includes the
`-mhcf=on` default archives it fixed — their decode wall is unmeasured.

**F6.** Multi-volume: 7z does not define it; not a gap — **note**, no
counterfactual available.

**F7. Raw `.lzma` is harness-only.** `fuzz_lzma_stream` covers raw decode
(fuzz/README.md:15); the CLI cannot produce raw `.lzma`, and no census or
bench row times the raw decode route (lazippy `decode_to_marker`). A
reviewer could not turn this into a parity claim today, but "decode is
receipted-closed" should not be read over the raw path either — it has only
the OOM-fix receipt (lazippy#13).

**F8. The census has never timed a member larger than 64 MB, and the runner
cells never timed one larger than 3 MB.** `run.sh:29` (`CENSUS_MAX_MB`
default 64); the CI census cell sets `CENSUS_MAX_MB: 3` (census.yml:51,96 —
v5/v8/v9/v10/v12/v14-v16 receipts are 3-member tables ≤ ~6 MB inputs,
`data/census-v8-x86_64.jsonl`: n=3); the box per-member receipts cap at
9 MB (`README.md:485`, "member cap 9 MB", 12/12). `weights.safetensors`
(269 MB) appears in **no** committed census receipt — the largest timed
member is tool.bin/62.5 MB (v1–v6 30-cell era). Per-member decode parity at
scale is a pattern-free claim: untested, and the scale tier is explicitly
out of scope (`README.md:8-9`).

**F9. AES+SHA-256 decode timing is absent everywhere.** It rides one fuzz
lane and fixtures (fuzz_decode_chain lane 15; `corpora/fixtures/archives/aes_lzma2.7z`);
no wall row exists, so "decode as fast as 7zz" has never been asked under
the crypto path (STATUS.md:27 — Bench ⬜).

**F10. The thread cell's decode row exists only at maximum width.** `run.sh:219-223`
times decode once, at `mb=$THREADS` (2 on runners, 4 on the box); there is no
decode 1→N CPU curve in any receipt while the encode side gets the full
1..N curve. "Bundled decode faster than 7zz (0.82–0.94×)" is therefore a
single-width claim per receipt (DECODE_LEDGER:12).

**F11. Chain-fuzz breadth and its committed corpus are thin and do not
compound.** `fuzz_decode_chain` covers 16 lanes but only ever produces
2-coder one-bond folders (plus the dedicated BCJ2/AES shapes):
`fuzz/fuzz_targets/fuzz_decode_chain.rs:77-111` builds exactly two-coder
graphs; no 3-coder chain (e.g. delta→BCJ→lzma2), no filter-under-PPMd/BZip2,
no delta-over-BCJ2 lane, and `extract_all_with_password` always runs with
the *correct* password (line 266) — the wrong-password path never rides the
fuzzer. Receipted depth: 6,442 execs @53/s (fuzz/README.md:167) vs
3.1 M execs for fuzz_parse. And the harness discards run-grown units every
session (all seven corpora restart from the 172 committed seeds;
`fuzz/corpus/*`), so no campaign accumulates depth. "No ⬜ remains in the
Fuzz column" (STATUS.md:41) is accurate about *cells*, not about coverage —
the fuzz closure is bounded by design (120 s sessions, seeds-as-floor,
crash inputs committed as manual regression gates: nothing in
`src/tests/` loads `fuzz/crashes/*.bin`, and no CI job runs cargo-fuzz at
all, `.github/workflows/*`).

---

## R2 — Receipts that could be attacked

**F12. The runner "receipts" cross three different x86_64 CPU families, and
the load-bearing deltas cross them.** env receipts: v5 + v10 + v16 = Xeon
Platinum 8573C; v8/v14/v15 = EPYC 9V74; v9x80 = EPYC 7763
(`data/env-v{5,8,9,10,14,15,16}*.json`). The encode move quoted as the
frag-queue recovery — v15 1.80× → v16 1.60× at 2 CPUs
(`README.md:647-648`) — compares EPYC 9V74 to Xeon 8573C. Worse, the v8→v9
"encode 1.03× → 0.91×" pair (README v8/v9) landed between commits that touch
neither encode path (`git log 5d3443d..8efa875`: CI + receipts only) — the
12% move is environment, not code, and the receipts never state that. Only
the v14→v15 pair (1.66 → 1.80, the granularity *regression*) is same-silicon.

**F13. Cross-arch "same-commit" rows compare three different oracle
versions: 7-Zip 25.01 (box arm64), 26.00 x64 (runner), 26.06 z (macOS
M1)** (`data/env-v17-box-queue.json`, `env-v9-x86_64.json`,
`env-v9-macos-arm64.json`). The v9 table's "same commit on three
arch/family combos" pin is honest about the commit and silent about the
oracle version spread; a reviewer could attribute part of the aarch64↔x86
decode-tier delta (1.41× vs 1.19×) to the oracle's own version delta.

**F14. Every runner receipt is single-shot, and the env schema does not
record that.** `run.sh:87-99` defaults `CENSUS_REPEAT=1`; receipted deltas
of 0.01–0.20 (v14 1.37, v15 1.31, v16 1.30 at 1 CPU) ride single process
launches. `env.json` (written by `run.sh:54-69`) has **no** field for
repeat count, member cap, or bundle selector — a receipt cannot
self-certify its noise discipline. The box receipts drift the same way on
the *control*: 7zz encode t=1 on the identical bundle reads 7.76 s (v11) →
5.98 s (v13) → 7.74 s (v17) across "quiet box" days — ±23% on 7zz itself
(`data/census-v{11,13,17}*.jsonl`), which v13's note ("partially box
state") acknowledges once and the rest do not.

**F15. v16's decode headline (0.82×) rides a window the receipt itself
flags as noise.** In v16 the 7zz decode control is 465 ms vs 335/336 ms in
v14/v15 (+39%) — `README.md:649` quotes "~±10%" box noise, but the winning
0.82× is kept as the headline instead of the confounded 0.93–0.94× band.
Counterfactual: the *honest* narowable statement is "0.82–0.94×, control
suspect in the 0.82 run."

**F16. The 4-CPU thread-cell rows compare us against a *different 7zz
archive*.** At t=4 the 7zz archive becomes 12,489,248–12,489,250 B vs
12,440,065 at t=1..3 (v17/v18 rows; -mmt=chunking changes bytes) — so the
t=4 us/7zz encode ratio (1.44×/1.46×) is not a matched-bytes comparison,
and no receipt notes it.

**F17. Receipt v7's numbers do not reproduce from its committed data.**
README:244-246 says "17/17 cells OK … ratio 0.962 / encode 1.52 / decode
1.40"; `data/census-v7-median-partial.jsonl` contains **15** complete cells
(12 silesia + access.log/aozora/armexe) recomputing to ratio 0.974 /
encode 1.45 / decode 1.40. Either the file or the narrative is the wrong
run; today `README.md:245-247` is not reproducible from the receipt it
names.

**F18. Receipt v10's bundle size doesn't match its committed rows.**
README:456 "27.5 MB in → **11.9 MB** archive"; the committed v10/v11..v18
rows say 7zz archive 12,444,066 B (12.44 MB), ours 12,475,695 B — neither
is 11.9 MB (`data/census-v10-thread-cell.jsonl`). Same figure repeated at
README:475-476 for v11.

**F19. STATUS.md's headline decode numbers trail its own receipts.**
STATUS.md:3 still says "bundled decode … **1.83×** on the box curve" and
"Census receipts v6–v14 are the instrument," but v17/v18 (owned by the
same sprint, committed at 4e2cd54/85b061c) hold 1.66–1.68× box bundle
decode and the frag-queue encode rows the same paragraph doesn't mention
(`data/census-v18-postfix-box.jsonl`: t=4 decode 253/152 ms = 1.66×).
AGENTS.md names STATUS.md the source of truth for position; it is two
receipt-generations stale on both numbers it quotes.

**F20. `x`/`e` never verify CRC while `7zz x` does — an interop behavior
gap the receipts never claim, and one that weakens the fuzz gate.**
`7zippy x` writes decoded bytes without checking the SubStreams CRC
(`src/cli.rs:560-628` — the only CRC gate is `cmd_test`, cli.rs:703-737);
`7zz x` fails a CRC-mismatching archive. The fuzz chain target even
documents the flip side: it passes crc=0 because "extract() never verifies
SubStreams CRCs" (`fuzz/fuzz_targets/fuzz_decode_chain.rs:131-134`), so
"successful decode" in the fuzz receipts is not a correctness signal.
Counterfactual: interop tests do verify bytes (fixtures, `diff -r`), so
this is a CLI-parity and gate-strength finding, not a decode-correctness
one.

---

## R3 — Missed opportunities / in-flight items (per the receipts)

**F21. Ledger #12's ("warm-dict HOLD") follow-up is named but unwired, and
the receipt it cites is unmerged.** The invert-the-HOLD condition — lazy
seed insertion without the upfront `match_finder.skip` sweep — lives only
in prose (`/tmp/h2-warm-dict/NOTES.md` §6: "a lazippy/lzma-rust2-side
redesign, named below as the only follow-up with headroom"); xzippy
misrepresents nothing, but `perf/warm-dict-fragments` is **pushed, not
merged** (xzippy origin/main = 8d45a33 = PR #14; the warm branch is
origin/perf/warm-dict-fragments), and no census or CLI wiring can engage
`XZIPPY_PAR_WARM` (7zippy's `run.sh` only sets `XZIPPY_PAR_THREADS` /
`XZIPPY_PAR_CHUNK`, run.sh:211). "HOLD (record-not-land)" is accurate;
"what a next campaign can lift today" (DECODE_LEDGER:72-74) overstates
wiring that exists.

**F22. `encode_all` (the batched queue route) exists on exactly one coder.**
`src/pipeline/lzma2.rs:122-136` implements it; `coder_trait.rs:39` defaults
`None` for everything else, so the receipt-value "sibling coders adopting
encode_all" (DECODE_LEDGER:78) is still unimplemented, and chained encode
has *no* production route at all: the CLI `-m` grammar (`src/cli.rs:501-511`)
takes no filter-chain spec, chains exist only through
`ArchiveBuilder::add_encoded_file` with caller-built folders (the fuzz
harness constructs its own two-coder graphs). **observation (premise
correction):** the charter's "x86 BCJ pre-filter runs serial per-file
inside its chain lane" limitation is not stated in any of these artifacts
— there is no chain-encode lane in production code to be serial; the named
limitation is the *absence* of the route (DECODE_LEDGER:78-79's "sibling
coders adopting encode_all").

**F23. The v15 granularity lesson is implemented and receipted, but only
ever at ≤4 cores.** The fragment queue + coordinator landed (xzippy#12
438026a → 7zippy#58 b36a87d → #60 7455a7b; receipts v16/v17 run the queue:
`data/census-v16-frag-queue.jsonl`, `census-v17-box-queue.jsonl` with the
knob on and 1.10×/1.44× at 3/4 CPUs). The charter's "#71" does not exist;
the lineage is #11 (chunk-parallel) → #12 (fragment queue) → #58 (budget)
→ #60 (wiring). The coordinator formula (`src/cli.rs:266-271`,
`cpus.div_ceil(par)`) is unit-tested, but no receipt anywhere exercises
>4 CPUs — the runner ceiling is 2, the box is 4 — so the queue's near-1-
worker failure mode (v15's lesson) is unbounded-untested above 4.

**F24. The priced-tier "measured impossible" verdict carries its own
unpaid bill.** The depth-sweep receipt records "gate cells were proxied
through lazippy's persistent drive; xzippy re-runs owed before any future
flip decision" (`README.md:418-427`); STATUS.md:3 then states "the encode
census-flip is measured impossible" without that caveat. One sentence of
honesty drifted out between the README and STATUS.

---

## R4 — Blind spots in the census itself

**F25. The two "census mixes" are different populations, and neither
receipts the other.** The wall census measures 30 members ≤64 MB
(+3-member runner cells, +12-member ≤9 MB box cells — F8); the decode
instruments (`spec_depth`/`decode_attr`, receipts #9–#13) measure **24**
members including weights.safetensors, which contributes 22.3% of census
rc bits and the largest single mass in every one of those pools
(condition2 §3: 79.9% of matched-walk mass; condition3 §3: 32.3% of
tree-walk mass). So the family-closing NO-GOs are computed on a mix whose
heaviest member has never been in a wall receipt, and the wall receipts'
heaviest member (tool.bin 62.6 MB) is inside every instrument pool. The
arithmetics don't cross-validate — a reviewer could say the "census mix"
shared by both claims is a fiction.

**F26. Extremes are untested: no dict ladder, no level sweep, no
>1 MiB-dict interop.** Everything measured sits at `-md=1m -mx=5`
(`run.sh:35`, `LEVELS "5"`); `-mx=1..9` never census'd; dicts >1 MiB never
wall-measured (the harness's fuzz-side dict fold caps at 8 MiB only on the
raw path, fuzz/README.md:15; the chain/2 lanes cap at 1 MiB,
fuzz_decode_chain.rs:51), while 7zz happily writes `-md=1536m` archives the
reader has never been receipted against. Counterfactual: "matched settings"
receipts are matched *at one point* of a two-knob space.

**F27. Same-archive A/B decode exists in the cell but is never measured**
— `multi.7zz.7z` and `multi.us.7z` are both on disk after a thread cell
(`run.sh:200-227`); the cross-checks `7zz t` ours / ours `t` 7zz run
untimed (pass/fail only). Adding the two timed cross rows would isolate
container-shape effects from engine speed on the very claim (F4) most
likely to fold them.

**F28. Receipt metadata can't self-certify (see F14):** missing
`repeat`, `max_mb`, `bundle` selector, and — most load-bearing — the
**sibling-crate HEADs**. 7zippy builds against path deps `../lazippy`,
`../lazippier` (fuzz/Cargo.toml, Cargo.toml); env receipts record only the
7zippy commit. Receipts v17→v18 argue from "both sibling mains synced to
the fuzz-era lands (lazippy #13 + #14, xzippy post-#12)" (`README.md:683`)
in prose; v16 was run against different sibling state. CI's
`checkout_siblings.sh` clones whatever is remote that day — no receipt can
later be reproduced as "the same binary."

---

## R5 — Errors (lines that a check-out-validates would flag)

**F29. The ledger's canonical decode-gap bound (1.12–1.45×, aarch64) is
not sourced from any committed receipt.** Committed per-member decode rows
read min 1.24× (v6, v17) and max 1.60× (v18, x-ray) / 1.58 (v6)
(`data/census-v6-final.jsonl`, `v17`, `v18`). DECODE_LEDGER:10 and
STATUS.md:3 both print "1.12–1.45×". The lower bound appears nowhere in
committed data; the upper bound understates the newest box receipt's worst
row (x-ray 1.60×) by 10%. Same numbers propagate to the README v9 table.

**F30. Ledger #12's warm row mixes sign conventions.** `DECODE_LEDGER.md:37`
says "HOLD #14a (−10..12% wall vs +0.16% bytes)"; the source receipt reads
"warm **pays ~10-12.5% of the splice's wall**" (i.e. warm/cold wall
+9.7..12.5% slower), and its measured byte effect is a *reduction* of
~0.05–0.16% of bundle bytes (`/tmp/h2-warm-dict/NOTES.md` §5-6). As
printed, a cold reader can parse it as a 10–12% win — the exact inversion
of the record.

**F31. STATUS's LZMA Fuzz cell says "🟡 blocked-fix" though both fixes it
blocks on are merged and re-run clean.** lazippy#13 (unsized cap, merged
aa3472c) and lazippier#13 (lc=0 shift, merged 98a74be) plus the post-fix
re-run receipt (fuzz/README.md:139-151, "clean") all exist; STATUS.md:13,38
still carry the blocked state and the "fix … not merged" framing survived
in the README's probe text either way.

**F32. The v0-era summary geomeans (encode 1.43 / decode 1.41,
`README.md:99-100`) don't reproduce from the committed v1 receipt**
(1.42/1.42, `data/census-v1-wrapper-era.jsonl` recomputed). Sub-0.01
drift, but it is the table every later chapter is re-baselined against.

**F33. Charter premise correction — "the fragment queue's claim in #71".**
No PR/file in any reviewed artifact carries a #71. The lineage receipts
are lazippy/xzippy-side xzippy#11 (chunk-parallel framing, 05dd0b3),
xzippy#12 (fragment-granular queue, 438026a), 7zippy#58 (budget,
b36a87d), #60 (CLI wiring, 7455a7b); the census fanout cell receipted all
of them in v16 (runner) and v17/v18 (box, "all lands" at main 55661/5566135).
Anything that intended "#71" should be re-cited before it's triaged.

**F34. The fragment-queue route's byte-identity doc is an overclaim.**
`src/pipeline/lzma2.rs:120-121`: "Stream bytes stay per-file identical to
[`Coder::encode`]'s route; only the scheduling moves." True only when no
file spans fragments; the census thread cells' knob-on bundle is the
cold-splice archive (12,475,695 B) — +0.21% over the knob-off archive
(12,449,946 B) — exactly the +0.21% the warm-dict receipt attributes to
cross-boundary dict loss (`/tmp/h2-warm-dict/NOTES.md` §3). The census
encode cells and the doc comment disagree about who is being timed
(census rows: correct-as-measured; comment: wrong for multi-fragment
files).

---

## Observations (cross-link to cite before promoting to findings)

- **observation: cross-link to cite** — DECODE_LEDGER's table collides two
  numbering systems: rows are numbered 1..12 while verdict cells reference
  receipts #9–#14a (row "11 | match-path tree windows | NO-GO **#13**").
  A reader following "see #11" lands on the h81 (run-keyed rows) receipt,
  not the trees one.
- **observation: cross-link to cite** — `run.sh:120` carries an unused
  `ENGINE=1`; `CENSUS_MULTI` is Linux-only (`command -v taskset`,
  run.sh:178), so every macOS receipt silently lacks the thread cell —
  v9-macos receipts are per-member only (correct, undocumented).
- **observation: cross-link to cite** — `report.py`'s decode ratio divides
  by *best-of-all-thread* 7zz (`report.py:107-108`) while ours is recorded
  as `thread:1` (`run.sh:155-156`) even post-parallel-extract — the
  receipt's own asymmetry (ours full-width since #50, row metadata stale).
- **observation: cross-link to cite** — profile-tier.md's encode deltas
  (±1.1%) sit inside its own ±1.6% identical-binary encode noise; only the
  decode claim is inside a validated floor.
- **observation: cross-link to cite** — fuzz receipts are session-scoped
  single-box (no CI anchor at all), while "clean" reads as a standing
  verdict in the table.

## What fails the literal bar today (the census's own rows, named)

- **decode, per-member, every single codec cell** — 1.24–1.60× across all
  committed full receipts (v6, v17, v18); geomean 1.36–1.41 on the box,
  1.15–1.19 on the 3-member runner cells (v5/v8/v9). No committed row
  shows at-7zz per-member decode anywhere.
- **encode on aarch64** — per-member us/7zz 1.05–1.89 (v17/v18), geomean
  1.27–1.32; the 30-cell era peaks at 2.59 (access.log, v6) — v0 wrapper
  era 2.79 (`README.md:77`).
- **ratio** — parity-ish but not uniformly: winexe.exe 1.037 and
  data.sqlite 1.017 rows (v0 table, `README.md:83,94`).
- **"faster than 7zz" receipts** exist only for: bundle decode on 2-CPU
  runners (0.82–0.94×) and x86_64 3-member encode (0.91×/1.03×/1.04×).

## Fuzz README open items (per its own text)

- nineteen quarantined shift-overflow inputs (17 `fuzz_parse_extract_solid`
  + 2 `fuzz_parse_extract`) + 1 OOM input are committed as
  regression "gates" but nothing automated consumes them (no src/tests
  hook, no CI job) — fuzz/README.md:139-151 vs `.github/workflows/*`.
- fuzz breadth on sibling **encode** APIs is named as open
  (DECODE_LEDGER:76-79); all seven targets are decode-side by design.
- PPMd/BZip2 archive-level seeds beyond codec-good form — explicitly
  named open (DECODE_LEDGER:79-81).
- the corpus-not-compounding policy (run-grown units discarded, 172 seeds
  as the floor) trades reproducibility for depth accrual — each 120 s
  session re-follows the same growth path.

## Committed receipt paths (the attachment table)

| receipt | data | env | coverage as committed |
|---|---|---|---|
| v1/v2/v4/v6 | `data/census-v1-wrapper-era.jsonl`, `…-v2-native-decode.jsonl`, `…-v4-stable-baseline.jsonl`, `…-v6-final.jsonl` | `env-v{n}.json` | 30/30 cells, ≤64 MB, level 5, dict 1m, single-shot |
| v5/v8/v9×2 | `data/census-v{5,8,9}*.jsonl` | sib. | **3 members ≤3 MB each**, runner, single-shot |
| v7 | `data/census-v7-median-partial.jsonl` | `env-v7.json` | **15** complete cells (README says 17) |
| v10/v12/v14/v15/v16 | `data/census-v{10,12,14,15,16}*.jsonl` | sib. | 3 members + fanout/8 bundle, t∈{1,2}, single-shot |
| v11/v13/v17/v18 | `data/census-v{11,13,17,18}*.jsonl` | sib. | 12 members ≤9 MB + fanout/8, t∈{1..4}, single-shot |

*Report by the adversarial review subagent (read-only; the only file
written is this one, uncommitted). No fuzz campaign was run; the listed
reps were verified by recomputation from the committed JSONL, not
re-measurement.*

## Round 5 — v20 landings (2026-12-05, read-only + live probes)

Reviewer scope: the chain census lanes + `CENSUS_CHAIN_MULTI` cell, the
decode-tap window redesign, the 32-lane fuzz extension, the narrowed census
v20 receipt. Method: full recomputation of the committed receipt from raw
rows (not spot-checks), live cross-engine probes (arm / delta:4 / queue-knob
routes, both directions, byte-compared), code-path reads on the tap/CLI
surfaces. The reviewer wrote only this report (findings F41–F53).

| # | verdict | what it was | landed as |
|---|---|---|---|
| F41 | error → fixed | STATUS quoted a chain-decode per-member band (1.27–1.66×) its own receipt contradicts (true band 1.28–2.45×, the 2.45 = chain_delta photo.jpg outlier) | STATUS band corrected receipt-verbatim, outlier named + annotated in the receipt |
| F42 | error → fixed | the ledger's "bundle rows decode faster than 7zz (0.82–0.94×)" repeats the unscoped claim — that band exists only on the 2-CPU runner cells; the box curve reads 1.38–1.68× (and 1.38× in v20) | JWT-style scoping: "runner cells only; box curve 1.38–1.68×" |
| F43 | error → fixed | `7zippy a -pPASS` silently wrote a plaintext archive (parsed `-p`, dropped by `Command::Add`, no `-o`-style rejection) | the `-p` AES encode route landed: `encode_aes_lzma2_folder_with_coder` in pipeline, `Command::Add.password` in the CLI, `-mlzma2[:<dict>]` as the inner coder's dict, chain-pair + non-lzma2 `-m` rejections, aes-feature-off config keeps compiling; CLI test pins AES-folder presence + wrong-password rejection, live probe: 7zz reads our AES archive with the password |
| F44 | error (minor) → fixed | `t` rejected a zero-stream archive (only empty-file entries) while `x`/`l` accept it | cmd_test's zero-stream branch ("Everything is Ok", no decode work); probed live on a 7zz-built zero-byte-member archive |
| F45 | error → fixed | report.py could not re-render the committed receipt (env loads only `parent/env.json`; the data dir keeps `env-v20-chain-lanes.json`) → wrong writer labels on rerun | `--env PATH` override; verified: the committed receipt regenerates byte-exact with the sibling env |
| F46 | blind spot → fixed | `sibling_heads` recorded "absent" for 6/8 crates the census binary links (plain dirs, not git checkouts) | run.sh falls back to each crate's declared `Cargo.toml` version before "absent" |
| F47 | blind spot → fixed | v20 outliers (chain_delta photo.jpg 2.45×/1.882×; winexe.exe x 0.682×) rode geomeans silently | annotated in the receipt as the unexplained residual |
| F48 | blind spot → fixed | a panic inside a tap window poisoned the window mutex for every later windowed test, and the thread-local flag never restored on unwind | `unwrap_or_else(into_inner)` + a Drop guard restores `IN_WINDOW` |
| F49 | nit → fixed | bump ran before decode_folder's AES early-return (failed password attempts counted) while the password route's decodes didn't count at all | bump moved after the AES check; the password route bumps its AES decodes |
| F50 | missed opportunity → opened | six decode lanes lose 1.5–2.5× with no attribution letter anywhere in-tree (bzip2 1.75, deflate64 1.61, AES 2.11, bcj 1.50, delta 1.55, chain 1.44–1.56 + bundle 2.14/2.19) | DECODE_LEDGER's new "Where the remaining decode walls live" section names the receipted numbers + the unmeasured candidate levers (sibling decode loops, bond-graph clone hop, per-folder one-worker decode) |
| F51 | nit → fixed | the fuzz never exercised the knob-ON fragment-queue route | the chain lanes build through `encode_chain_folders_batched` now, and shape bit 0x40 flips `XZIPPY_PAR_THREADS=2`/`XZIPPY_PAR_CHUNK=65536` per exec (removed after) — both legs covered |
| F52 | nits → fixed | even-N "median" took the lower sample; `$WORK/multi-in` accumulated stale members across reruns; unknown-lane success wrote no `encode_*_us` row; a stale tap-test comment miscounted the fixture's slots | upper-middle even-N + comment; `rm -rf` before staging; if/else success row; comment corrected to the fixture's real 3 sub-streams |
| F53 | nit → fixed | receipt provenance gap (env commit e0203a9, `dirty: 5` = untracked scratch, landed at later heads) | `_landed` provenance line in the receipt; the 5 scratch files deleted so future env `dirty` counters stay meaningful |

Reviewer-verified-clean areas recorded as-is: chain lane interop
(byte-exact both directions incl. the queue knob), tap worker-adoption
completeness (the only thread fan-out is `extract_all_grouped`, all four
extract surfaces ride it), receipt arithmetic (full recomputation), the
chain-vs-sibling constants and lane alignments, the disclosed F8/F22
semantics notes, and the fuzz seeds' lane-byte coverage.
