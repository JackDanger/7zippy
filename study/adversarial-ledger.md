# adversarial-ledger — the family standing-ledger consistency attack, 2026-12-09

Adversarial sweep over the standing claim: **"every standing-table row
(STATUS.md, DECODE_LEDGER.md, docs/board/sprint-2026-11-30/ LANE_AGREEMENT.md,
data/receipt-*.md) reproduces from its own census-\*.jsonl on disk"** — run
against 7zippy origin/main `893beef` (post-PRs #92/#93/#94), 2026-12-09.
A prior adversarial round exists (`review/adversarial-ledger`, PR #72,
2026-12-04, F0–F5x findings); this round attacks the post-confidence-round
state, and only NEW counterexamples are reported as hits. Known prior
failures (F60 bzip2 receipt-vs-file, F61 thread-cell mislabel) are only
noted where they still sit unrepaired, never re-counted as new findings.

Repo state: `git rev-parse HEAD` → `893beef` (Merge PR #94), branch `main`,
clean tree at sweep start.

## Method and tools

Three aggregation conventions exist on this box. Every numeric standing row
was recomputed under all three before being judged:

- **T1 (strict thread-1)** — the standing convention, defined in
  `CONFIDENCE_ROUND_OVERSEER.md` L10–L11 ("ours/7zz medians per (corpus,
  level), geomeaned") and pinned into the standing rules by the F60/F61
  errata: rows with `status=ok`, thread in (1, None) (threadscal lanes keep
  all threads); median per side per (corpus, level, thread); ratio per key;
  geomean per lane.
- **R (repo tool)** — `scripts/census/report.py --env data/env-v*.json`:
  ours thread-1 row divided by the *fastest* 7zz row (all thread counts),
  geomean across members — the generator that produced the receipt-v19…v27
  lane sections.
- **B (overseer footnote script)** — the check actually pasted at the bottom
  of `CONFIDENCE_ROUND_OVERSEER.md` (lines 222–238): per lane, both sides
  collapse to the **last** matching row in file order (thread-1 filter
  applies) — one arbitrary-member pair per lane, in this corpus order
  `squishy/winexe.exe`.

Recompute engine (committed here): `study/recompute.py` (T1 + B, member
attribution), `study/targeted.py` (per-thread pairing, mean variant),
`study/collect.sh` (batch: report.py renders + recomputes for all 18 census
files into `/tmp/adv-ledger/`).

---

## CHECK 1 — receipt table vs its own census file

### CHECK 1.1 — receipt-v28-codec-fixround.md standing table vs census-v28-codec-fixround.jsonl (T1 method the receipt itself names) → **HIT: broken on 8 of 10 rows**

```
CHECK  receipt-v28 "v28 row" column vs its own census file under strict t=1
result FAIL — every numeric row matches only the single-member "last-row"
       pairing (B), and 7 of 8 member-independent rows do not equal the
       stated medium (T1) or the repo tool (R)
command: python3 study/recompute.py docs/board/sprint-2026-11-30/data/census-v28-codec-fixround.jsonl
```

| v28 receipt cell (claimed) | T1 recompute (true) | B = which member | report.py R |
|---|---:|---:|---|
| decode (lzma2 base) 0.989 | **1.0106** | 0.9894 = squishy/winexe.exe | 1.02 |
| decode_chain_arm 1.011 | **1.0155** | 1.0110 = winexe | 1.02 |
| decode_chain_bcj 1.001 ("parity") | **0.9251** | 1.0010 = winexe | 0.98 |
| decode_lzma (raw) 1.043 | **1.1062** | 1.0435 = winexe | 1.11 |
| decode_aes_lzma2 1.046 | **1.0693** | 1.0461 = winexe | 1.07 |
| decode_ppmd 0.919 | **0.9353** | 0.9186 = winexe | 0.97 |
| encode_lzma (raw wall) 0.569 | **0.6082** | 0.5686 = winexe | 0.608 |
| encode_ppmd 1.029 | **1.0011** | 1.0288 = winexe | 1.001 |
| x walls "0.994–1.062" | lane geos **0.9631–1.1126**; member range 0.9042–1.3652 | [0.9941, 1.0619] = the six winexe x walls | same class |
| encode bundles "1.332–1.381" | lanes **1.2576–1.2838** | [1.3321–1.3806] = winexe | 1.258–1.284 |

Raw member printout (the receipt's differences are not floating-point noise;
each claimed value is the `squishy/winexe.exe` member's own pair, the last
corpus block in the JSONL):

```
---- members of decode in census-v28-codec-fixround.jsonl        (excerpts)
    silesia/xml                  level=5 t=1 ... ratio=0.9474
    squishy/markup.xml           level=5 t=1 ... ratio=1.0967
    squishy/symbols.dwarf        level=5 t=1 ... ratio=0.9070
    squishy/winexe.exe           level=5 t=1  ns_us=5.281e+07 ns_7zz=5.337e+07 ratio=0.9894  <- receipt's "0.989"
---- members of decode_lzma
    silesia/reymont  ... ratio=1.2081 ; squat squishy/symbols.dwarf ratio=1.7634
    squishy/winexe.exe  ns_us=5.526e+07 ns_7zz=5.296e+07  ratio=1.0435        <- receipt's "1.043"
```

Decode-side byte counts: the census holds 12 members per decode lane
(decode\_\*/\_us = 12 rows; decode\_\*/\_7zz = 48 rows = threads 1–4 × 12);
the receipt's head asserts "strict t=1 recompute, all 792 rows ok / 0 FAIL"
(792 ok rows — true). The numbers that failed are the *aggregates*.

Downstream interpretation rows broken by the same values:

- receipt-v28 §"How this reads against the standing goal": "every decode lane
  in the standing census sits at or under oracle parity (0.92–1.05×) …
  ppmd under" — the file's own T1 read: lzma2 base **1.011** (>1), decode_lzma
  **1.106**, decode_aes **1.069** — all above the printed 0.92–1.05 band; the
  "lzma2-at-parity" headline is above parity by 1.1% (t1) / 2% (best-7zz).
- `STATUS.md` "Current focus" v28 quote (line 33: "0.989 lzma2 base / 1.011
  chain_arm / 1.001 chain_bcj / 1.043 raw-lzma / 1.046 aes / 0.919 ppmd … x
  walls 0.994–1.062; encode walls … (raw-lzma 0.569 wrapper band, bundles
  1.33–1.38×") — same values, same non-reproduction.

### CHECK 1.2 — receipt-v28's "v24 row" history column vs census-v24-corrected-rank.jsonl → **HIT: 7 of 8 cells are again single-member readings, and disagree with receipt-v24's own table**

```
command: python3 study/recompute.py docs/board/sprint-2026-11-30/data/census-v24-corrected-rank.jsonl
```

| receipt-v28 "v24 row" cell | census-v24 T1 | B (winexe pair) | receipt-v24's own v24 table value |
|---|---:|---:|---:|
| decode (lzma2 base) 1.075 | 1.0748 ✅ | 1.0816 | 1.080 (best-7zz) |
| decode_chain_arm 1.146 | **1.1278** | 1.1463 = winexe | 1.129 |
| decode_chain_bcj 1.123 | **1.1020** | 1.1234 = winexe | 1.107 |
| decode_lzma (raw) 1.080 | **1.0766** | 1.0802 = winexe | 1.097 |
| decode_aes_lzma2 1.103 | **1.1108** | 1.1027 = winexe | 1.113 |
| decode_ppmd 0.951 | **0.9550** | 0.9511 = winexe | 0.966 |
| encode_lzma 0.552 | **0.5833** | 0.5517 = winexe | 0.583 |
| encode_ppmd 1.023 | **0.9881** | 1.0229 = winexe | 0.985 (receipt-v21 render) |

One column, three different provenances: T1 (lzma2), winexe-singletons
(7 cells), and best-7zz (the predecessor's own values it purports to quote).
The v28 receipt's "v24 row" column does not reproduce from census-v24 and
does not even agree with receipt-v24's own table on 5 lanes (chain_arm
1.146 vs 1.129, chain_bcj 1.123 vs 1.107, decode_lzma 1.080 vs 1.097,
aes 1.103 vs 1.113, ppmd 0.951 vs 0.966).

### CHECK 1.3 — every other committed receipt reproduces from its own file → **PASS, except two size rows (HIT 1.3b)**

The v19–v27 receipts are `report.py` renders committed verbatim; regenerating
each from its own JSONL reproduces its numbers byte-for-byte:

```
CHECK  every committed receipt vs the repo tool regenerated from its own census file
result PASS — wall/decode/x/encode-wall numeric lines identical (v19…v27), member tables identical
command: for f in docs/board/sprint-2026-11-30/data/receipt-*.md; do stem=$(basename "$f" .md); r=/tmp/adv-ledger/report-census-${stem#receipt-}.md; d=$(diff <(grep -E "^- (archive ratio|encode wall|decode wall|x wall)" "$f") <(grep -E "^- (archive ratio|encode wall|decode wall|x wall)" "$r") | grep -c '^[<>]'); echo "$stem wall_line_diffs=$d"; done
  → receipt-v19: 0; v20: 0; v20b–v20f: 0; v21: 0; v22a/v22b: 0; v23/v23a: 0;
    v24: (hand table — see 1.2/1.3b); v25: 0; v25b: 0; v26: 0; v27: 0
member-row pass: same loop over member rows → 0 diffs on every v19–v27 receipt.
```

Cross-checks that also reproduce: the F61 t-cell table (LANE_AGREEMENT
"t1 1.21 / t2 1.53 / t3 1.10 / t4 1.47; chain t4 1.73–1.77") =
T1 per-thread cells 1.2099 / 1.5338 / 1.0995 / 1.4684, chains 1.7340/1.7663;
`STATUS.md` current-focus runner quotes v14 0.94 (=0.9375), v17/v18 t4
1.68/1.66, and the v20 tscal cells (arm t4 1.88 = 1.8792 encode, bcj
1.69 = 1.6882, full-width bundle decode 2.14 = 2.1422 and 2.19 =
2.1857), the v26 crossover 3-dp quotes
in `STATUS.md` line 35 (1.008 / 1.007 / 0.985 = best-7zz raws
1.0080/1.0067/0.9851 — note: best-7zz convention, while T1 reads
1.000/0.997/0.984), receipt-v25's 1.041/1.059, the v20b–f addendum quotes,
v27 ppmd cell (ENCODE 0.992 = T1 0.9919; DECODE 0.976 = best-7zz raw 0.9759).

Known prior failure still standing in its own file (not a new finding):
`receipt-v24-corrected-rank.md` still prints the F60 row `| bzip2 | 1.208 |
1.196 | 1.164 |` while its own file reads T1 0.8628 / best-7zz 1.164 — the
erratum annotations live in `STATUS.md` (line 36/39) and
`DECODE_LEDGER.md`, not in receipt-v24 itself.

#### CHECK 1.3b — the hand-maintained "Sizes: lzma2 0.987" rows (receipt-v23 §344, receipt-v24 §27) → **HIT, new**

Both hand tables print `lzma2 0.987` for archive size; both of their own
census files read **0.9941** (and the committed renders of those files print
0.994 — the hand line contradicts the receipt's own tool output in the same
file). Every neighbouring size value in the same sentence reproduces
(chains 0.991–0.996, ppmd/bzip2 1.003, aes 0.994, lzma 1.084, deflate
1.026, deflate64 1.079) — only the lzma2 cell is off:

```
CHECK  "Sizes: lzma2 0.987" vs own census file (receipt-v23 and receipt-v24)
result FAIL — encode-pair bytes_out geomean = 0.9941 in both files; neither
       census contains 0.987 on any aggregation tried (T1/median/best-7zz
       render = 0.994)
command: python3 - <<'EOF'  (encode_7zz/encode_us bytes_out pairs, geomean)
   → census-v23-campaign-rank: geomean=0.9941 n=12
     census-v21-baseline:      geomean=0.9941 n=12
     census-v24-corrected-rank: geomean=0.9941 n=12
```

`grep -rn "0\.987" …` — the claim lives only in the two hand size lines,
both descendants of one stale carry; it is a NEW (non-F60/F61) receipt-vs-
file row pair, same class, favorable direction (0.994 known > 0.987 printed).

### CHECK 1.4 — row/FAIL accounting in receipt-v28 ("792 rows 0 FAIL") → **PASS**

```
CHECK  census-v28 row/status counts vs "all 792 rows ok / 0 FAIL"
result PASS — statuses:{'ok': 792}; 792 = row count; failure counters empty
command: python3 study/recompute.py docs/board/sprint-2026-11-30/data/census-v28-codec-fixround.jsonl   (header line prints StatusCode counts)
```

---

## CHECK 3 — LANE_AGREEMENT.md: disagreement lanes still disagreeing after the flags → **HIT**

The bzip2 row (marked ✅ resolved, "tables…corrected") carries a census cell
`0.884 strict-t1 (v24)`. The overseer's own receipt (`CONFIDENCE_ROUND_OVERSEER.md`
§2, the receipt that created the flag) recomputed the same lane from the
same file as **0.863** and F60's erratum in `STATUS.md` repeats 0.86–0.88.
Two standing receipts disagree on the same lane value *today*, and the
LANE_AGREEMENT cell is doubly wrong under its own stated method label: the
true strict-t1 value is 0.8628, and 0.8841 is again the winexe singleton:

```
command: python3 study/recompute.py docs/board/sprint-2026-11-30/data/census-v24-corrected-rank.jsonl
  decode_bzip2   n=12 geo=0.8628  (T1)
  ---- method B: decode_bzip2 ratio=0.8841 member=squishy/winexe.exe/5 t=1
```

Same class, unflagged, in the same table:

- `delta | 1.134 (v24; rider = the LZMA2 band)` — true T1 1.1476 (the
  overseer's own §2 says 1.148, and receipt-v24's table says 1.148).
  1.1341 = winexe singleton again. The lane-agreement table's census cell is
  1.2% off its own source and disagrees with both other standing carriers.
- `lzma decode … census … 1.077–1.082 (v24; re-read at v28)` — 1.077
  reproduces (v24 T1 1.0766), but the "re-read at v28" leg 1.082 matches no
  census-derived value on disk: v28 T1 = 1.1062, best-7zz = 1.1130, winexe
  pair = 1.0435, v24 best-7zz = 1.0971. The actual v28 raw-lzma read (1.11)
  also sits at the top of the harness window it is flagged against
  (0.975–1.107), not under it.
- Convention mixing inside one table: the ppmd row's census cells are
  best-7zz raws (ENCODE 0.992 = T1 0.9919 ✅; DECODE 0.976 = best-7zz
  0.9759, while T1 = 0.9646) and the deflate/deflate64 cells are strict-t1
  (0.626/0.713) — both live unlabelled in the same census column.

---

## CHECK 2 — every version/commit/PR named in STATUS.md resolves → **PASS (31 PRs, 7 commits, 6 digests/versions; 1 tree-identity nit)**

Every `crate#PR` / `crate PR #N` / bare `#N` citation in STATUS.md,
DECODE_LEDGER.md, LANE_AGREEMENT.md, receipt-v24 and receipt-v28 was
resolved against the GitHub API; merge state and titles recorded. All
resolve; `#14` ("renames … land in PR #14's direction when resumed") is
open-unmerged exactly as STATUS states.

```
CHECK  PR citations resolve (state/merged/title printed per row)
result PASS — 30/30 closed+merged as claimed; 7zippy#14 open-unmerged (claimed "pending")
command: for spec in "7zippy 14" "7zippy 46" ... "aeszippy 3"; do gh api "repos/JackDanger/$1/pulls/$2" --jq '"\(.state) \(.merged_at // "UNMERGED") JackDanger/'$1'#'$2' \(.title)"'; done
  (full transcript below; decodes: 7zippy 14/46/50/58/60/62/66/71/87/92/93/94,
   lazippy 3/11/12/19/21/24/25, xzippy 4/7/9/11/12/17/18/19/21/22, gzippy
   490/494, bzippy2 2/4, pippyzippy 1/2/3, jumpzippy 1/2/4, deltazippy 1,
   lockzippy 4/5, aeszippy 2/3 — aeszippy#2 open-unmerged, cited as "pending
   rename PR#2" in LANE_AGREEMENT, consistent)
```

Commit-level citations in the standing battery:

```
CHECK  receipt-v28's sibling provenance commits tie to the PRs claimed
result PASS — lazippy 4b01e929fb9b == "Merge pull request #25 from
       JackDanger/perf/decode-xzippy-steps"; xzippy 1dbad92d8d2e == "Merge
       pull request #22 from JackDanger/study/decode-fanout-empty-row";
       each commit's associated-PRs list = exactly the PR cited
command: gh api repos/JackDanger/lazippy/commits/4b01e92 --jq '...'; gh api repos/JackDanger/lazippy/commits/4b01e92/pulls --jq '...'
command: gh api repos/JackDanger/xzippy/commits/1dbad92 --jq '...'; gh api repos/JackDanger/xzippy/commits/1dbad92/pulls --jq '...'
```

```
CHECK  census env commits exist in the repo (v21 fbfedd45e004, v26
       048b34fbf4da, v27 4aa020dec7ba, v22a 2051c94e5515, v20b/v20c
       3370accf886d)
result PASS — all five `git cat-file -t` = commit
command: git cat-file -t fbfedd45e004   (… four more)
CHECK  receipt-v28's "same content as origin/main a9f5aa1 tree" — result
       PASS for src/ with a wording nit: `git diff --stat a9f5aa1 6876ab5`
       differs by one non-src file (scripts/checkout_siblings.sh, +3/−6,
       changed by 23a3946 between the two); `git diff --stat a9f5aa1
       6876ab5 -- src/ Cargo.toml Cargo.lock build.rs` = 0 lines, so the
       binary-provenance claim holds; the literal "same content" phrase
       overstates by one scripts file.
```

Pinned digests/versions named by the standing tables all resolve:

```
CHECK  SHA/digest citations resolve in-repo
result PASS — bzippy2 winexe pin 4c9d082ee20f0d9e… == corpora/squishy/
       MANIFEST.json:191; fuzz quarantine 1ec8bc62…8cea0 == sha256sum
       fuzz/crashes/fuzz_lzma_stream_unsized_walk_unbounded_alloc_01.bin
       (1ec8bc62680e1ab1…); lazippy byte-identity digests c6470f7d… /
       ce55ac1a… / 35e3c8b7… all present in the PR #25 diff (gh pr diff 25 --repo JackDanger/lazippy)
CHECK  version citations resolve (Cargo.lock)
result PASS — gzippy 1.0.2 ("the umbrella's `gzippy = "1.0"` pin → 1.0.2"),
       jumpzippier 0.0.2, lockzippy 0.0.2 — all three as the STATUS table says
```

Bounded to the standing tables: the 7zz binary pins ("25.01 arm64",
"26.06") are env-file claims of boxes this sweep does not run on and are
not re-verified here (env files carry them verbatim; vendor/bin/7zz absent
on this box).

## CHECK 4 — the eight confidence-audit inventories vs strongest-known competitor classes on crates.io/sourcehut as of 2026-12-09 → **no NEW miss; one known miss still unrepaired, staging classes otherwise complete**

The eight audit receipts live at `study/confidence-audit-<crate>.md` on each
sibling's main (all fetched 2026-12-09; sizes 9–17 KB). Their inventoried
competitor sets, quoted from the files:

| audit | competitor set staged (from the receipt) |
|---|---|
| lazippy#24 | 7-Zip SDK C + arm64 `LzmaDecOpt.S` asm, p7zip 16.02, liblzma 5.6.4, lzma-rs (carried, unmatched — flagged), lzma-rust2 ×2 |
| xzippy#21 | 7-Zip Lzma2Dec.c + LzmaDecOpt.S (enc+dec), xz 5.6.x liblzma chains — 7zz asm leg tie-within-noise receipted |
| gzippy#494 | libdeflate 1.25 (`libdeflater`), isa-l, zlib-ng (via flate2/libz-ng-sys), zlib 1.3.1, miniz 3.0.2; deflate64 leg = zlib contrib infback9 ONLY |
| bzippy2#4 | bzip2 1.0.8 C, bzip3 1.5.5, 7-Zip 26.06, libarchive 3.8.11; libbz2-rs-sys named and benched ("the line-for-line port already benched here as the wrapper baseline"); pbzip2/lbzip2 ruled same-libbz2 wrappers |
| pippyzippy#2 | 7-Zip 26.06 C, pyppmd/07508e8 var.H-lineage 2017, ppmd-turbo 0.2.3, ppmd-rust 1.4 + 1.5.2, ppmd-sys, ppmd-core; phantom briefs (ppmd-rs, cmp_leftpad) receipted as crates.io 404s |
| jumpzippy#4 | 7-Zip 26.06 converter registry (Bra.c + Bra86.c + BraIA64.c), xz 5.6.4 simple filters ×6 ISAs, SIMD-BCJ absence verified by direct tree inspection (ISA-L has no BCJ; both upstreams mark converters NO_VECTORIZE) |
| deltazippy#1 | 7-Zip 26.06 Delta.c, liblzma 5.8.5 delta; in-tree SIMD absence verified both upstreams |
| lockzippy#4 | OpenSSL 3.5.4 EVP (AES v8 + AESNI pipelines), mbedTLS 3.6.4 AES-CE, tiny-AES-c |

Candidate "strongest-known class that existed by 2026-12-09" names not
staged as instances, checked on crates.io 2026-12-09 (API responses shown):

```
CHECK  candidate class instances exist / date back past 2026-12-09
result — zlib-rs 0.6.9 (created 2024-02-23): NOT STAGED by gzippy#494;
       same class as its benched zlib-ng (zlib-ng decode is staged) → no new
         counterexample;
       libbz2-rs-sys 0.2.7 (created 2024-12-04): STAGED and benched by bzippy2#4;
       aws-lc-rs 1.19.0 (2023-04-11) and ring 0.17.14: NOT staged by lockzippy#4 —
         same OpenSSL/BoringSSL hardware-AES class as its benched OpenSSL and mbedTLS rows;
       ppmd-rs / cmp_leftpad: 404 (matches the pp audit's 404 receipt)
command: curl -sS https://crates.io/api/v1/crates/zlib-rs | python3 - (… foreach — outputs above)
```

The one miss an inspection found is the very one the confidence round's own
overseer already receipted (CONFIDENCE_ROUND_OVERSEER.md, smaller errata):
**gzippy#494's deflate64 leg stages no 7-Zip CDeflate64 decoder** — the
family's own census oracle for that lane (decode_deflate64 ours/best-7zz
0.713 strict-t1, every row ours-under) — and the audit's sentence
"no audited vendor encodes deflate64" / "ours is the only audited
implementation with a fast deflate64 decoder" (audit-gzippy.md §6 / encode
table) contradicts the family census deflate64 rows on its own disk
(census-v24: encode_deflate64 ours/7zz geomean 0.2865, x_deflate64 0.85
ours-under per member). **Known** (overseer erratum), still unrepaired in
the audit file on main today — counted once as a carried erratum, not a
new find.

Also verified as already-receipted (not re-flagged): the
"deflate64: the only audited vendor" sentence (same gz audit), lzippy#24's
lzma-rs "carried, unmatched" row, and the post-#86 jumpzippy quote of a
pre-v25 chain band — all in the overseer's own errata.

**CHECK 4 verdict: no strongest-known class missing from any audit
inventory on disk beyond the overseer-receipted gz deflate64 leg,
confirmed by direct inspection of all eight inventories + crates.io
existence/date checks (zlib-rs, libbz2-rs-sys, aws-lc-rs, ring — all
pre-2026-12-09, all same-class as something staged).**

---

## Minimal repro

The smallest standalone reproduction of the standing-failure counterexample
(receipt-v28's standing table = single-member readings, labeled "strict
t=1 recompute"):

```
cd 7zippy   # at merge 893beef (post-#94)
python3 study/recompute.py docs/board/sprint-2026-11-30/data/census-v28-codec-fixround.jsonl
#   → decode                       n= 12 geo=1.0106 min=0.9070 max=1.0967   (T1 truth)
#   ---- method B: decode ratio=0.9894 member=squishy/winexe.exe/5 t=1     (receipt's "0.989")
#   → decode_lzma                   n= 12 geo=1.1062                        (T1 truth)
#   ---- method B: decode_lzma ratio=1.0435 member=squishy/winexe.exe/5 t=1 (receipt's "1.043")
python3 scripts/census/report.py docs/board/sprint-2026-11-30/data/census-v28-codec-fixround.jsonl \
        --env docs/board/sprint-2026-11-30/data/env-v28-codec-fixround.json | grep "Geomeans over" -A3
#   → archive size (ours/7zz): 0.994 / encode wall 1.27 / decode wall (ours/best 7zz): 1.02
```

Row pairs (receipt table cell ↔ census file value, same aggregation the
receipt's header names):

| file : cell (provenance it claims) | census file value (strict t=1) | singleton the cell actually equals |
|---|---:|---:|
| receipt-v28.md : decode (lzma2 base) 0.989 ("strict t=1") | 1.0106 | winexe 0.9894 |
| receipt-v28.md : decode_chain_bcj 1.001 ("parity") | 0.9251 | winexe 1.0010 |
| receipt-v28.md : decode_lzma 1.043 | 1.1062 | winexe 1.0435 |
| receipt-v28.md : decode_aes_lzma2 1.046 | 1.0693 | winexe 1.0461 |
| receipt-v28.md : decode_ppmd 0.919 | 0.9353 | winexe 0.9186 |
| receipt-v28.md : encode_lzma 0.569 | 0.6082 | winexe 0.5686 |
| receipt-v28.md : encode_ppmd 1.029 | 1.0011 | winexe 1.0288 |
| STATUS.md :33 v28 quote — same six values as above | — | — |
| receipt-v28.md : encode bundles band 1.332–1.381 | 1.2576–1.2838 | winexe [1.3321, 1.3806] |
| receipt-v28.md : x walls band 0.994–1.062 | lane geos 0.9631–1.1126 | winexe [0.9941, 1.0619] |
| receipt-v28.md : "v24 row" chain_arm 1.146 | 1.1278 | winexe 1.1463 |
| receipt-v28.md : "v24 row" chain_bcj 1.123 | 1.1020 | winexe 1.1234 |
| receipt-v28.md : "v24 row" decode_lzma 1.080 (≠ predecessor's own 1.097) | 1.0766 | winexe 1.0802 |
| receipt-v28.md : "v24 row" aes 1.103 / ppmd 0.951 / enc_lzma 0.552 / enc_ppmd 1.023 | 1.1108 / 0.9550 / 0.5833 / 0.9881 | winexe 1.1027 / 0.9511 / 0.5517 / 1.0229 |
| LANE_AGREEMENT.md : bzip2 census cell "0.884 strict-t1 (v24)" | 0.8628 | winexe 0.8841 |
| LANE_AGREEMENT.md : delta census cell "1.134 (v24 …)" | 1.1476 | winexe 1.1341 |
| LANE_AGREEMENT.md : lzma census "…re-read at v28: 1.082" | (v28) 1.1062 | matches no census aggregate on disk |
| receipt-v23§344 / receipt-v24§27 : "Sizes: lzma2 0.987" | 0.9941 (bytes pairs) | matches no census aggregate on disk |

Mechanism: the footnote script at the bottom of `CONFIDENCE_ROUND_OVERSEER.md`
(L222–238) aggregates `pairs.setdefault(lane,{})[side]=r` — the **last** row
per side in file order — while presenting "ours/7zz medians per (corpus,
level), geomeaned" ("the check above ran twice, stable"). The committed
census JSONLs append each member's rows last-block-wins, so the "last row"
is always `squishy/winexe.exe`, and every lane value produced by that
snippet is that one member's ratio. The v28 standing battery, its STATUS
current-focus quote, LANE_AGREEMENT's bzip2/delta cells, and the v24
history column were all taken from output of that script's semantics (or
equivalent), not from any 12-member aggregate the stated method — or the
repo's own report.py — computes from the same JSONL.

## Transcripts (verbatim, the checks above)

### gh api PR sweep (CHECK 2, loop output trimmed to the `\(.state) \(.merged_at) repo#n title` lines)

```
open UNMERGED JackDanger/7zippy#14 refactor: fold BCJ in-tree; rename jumpzippier→bcjzippy, lockzippy→aeszippy
closed 2026-12-01T16:03:36Z JackDanger/7zippy#46 container: parse solid multi-file bundles (SubStreamsInfo sub-streams, dir entries)
closed 2026-12-01T18:43:58Z JackDanger/7zippy#50 perf: CLI extract — `t` fans out over cores, folder jobs claim largest-first
closed 2026-12-01T23:45:21Z JackDanger/7zippy#58 perf(cli): the encode fan-out shares the CPU budget with the chunk-parallel route
closed 2026-12-02T01:18:22Z JackDanger/7zippy#60 cli: drive xzippy's fragment queue for lzma2 multi-file encodes
closed 2026-12-02T05:48:14Z JackDanger/7zippy#62 fuzz: libFuzzer harness over the container parser (3 targets, first receipt)
closed 2026-12-02T10:55:01Z JackDanger/7zippy#66 fuzz: chained-coder decode lanes — writer-built chain archives, input-mangled, through the parse→extract route
closed 2026-12-05T00:34:34Z JackDanger/7zippy#71 perf(pipeline): BCJ/delta chains ride the fragment-queue encode route
closed 2026-12-08T01:11:47Z JackDanger/7zippy#87 perf(bcj): in-place BCJ hop via Coder::decode_owned
closed 2026-12-09T02:57:23Z JackDanger/7zippy#92 audit: confidence-round overseer — family sweep over the 8 per-crate audits (F60/F61 errata + crank list)
closed 2026-12-09T02:44:20Z JackDanger/7zippy#93 v27.x: F60/F61 standing-table errata + LANE_AGREEMENT.md + sibling submodule fix
closed 2026-12-09T06:37:03Z JackDanger/7zippy#94 v28 codec-fix-round standing battery + lane reconciliation
closed 2026-11-30T09:10:46Z JackDanger/lazippy#3 feat: native LZMA encoder prototype (range encoder + greedy parse)
closed 2026-12-01T13:24:51Z JackDanger/lazippy#11 perf(enc): size the priced parse's price rows to what the parse consults
closed 2026-12-02T09:05:58Z JackDanger/lazippy#12 bench(enc): priced-tier depth-sweep instrument; verdict recorded, no code change
closed 2026-12-07T06:46:45Z JackDanger/lazippy#19 perf(decode): child fan-out tree walks — +11.7% decode wall, 7zz gap 1.275× → 1.142×
closed 2026-12-07T07:41:41Z JackDanger/lazippy#21 perf(decode): decode straight into the output (+6.1% .lzma, +8.7% LZMA2, +10% 7zippy t); rep-gate fan-out measured NO-GO
closed 2026-12-09T01:43:55Z JackDanger/lazippy#24 audit(lazippy): confidence GRID vs 7-Zip SDK C, liblzma 5.6.4, p7zip 16.02, lzma-rs, lzma-rust2
closed 2026-12-09T04:58:48Z JackDanger/lazippy#25 perf(decode): adopt xzippy's decode step-set into the raw LZMA path
closed 2026-11-30T09:15:01Z JackDanger/xzippy#4 feat(decode): native LZMA2 chunk walk + LZMA engine over lazippy primitives
closed 2026-11-30T12:36:26Z JackDanger/xzippy#7 perf(encode): default 7z-facing LZMA2 encode back to wrapper path
closed 2026-12-01T05:48:25Z JackDanger/xzippy#9 feat(encode): 7z-facing native LZMA2 encode through the priced parse tier
closed 2026-12-01T20:50:51Z JackDanger/xzippy#11 feat(encode): chunk-parallel LZMA2 framing behind XZIPPY_PAR_THREADS (prototype)
closed 2026-12-02T00:58:24Z JackDanger/xzippy#12 perf(encode): fragment-granular work queue across the encode file set (xzippy) + CLI wiring (7zippy)
closed 2026-12-07T08:02:38Z JackDanger/xzippy#17 perf(decode): adopt lazippy's fan-out tree walks in the LZMA2 engine
closed 2026-12-07T08:47:51Z JackDanger/xzippy#18 perf(decode): decode straight into the output — output-backed window (raw LZMA2 1.073×, 7zippy t 1.26× → 1.15× of 7zz)
closed 2026-12-08T08:49:01Z JackDanger/xzippy#19 perf(decode): xzippy's own range decoder, measured against 7-Zip's LzmaDec (census lzma2 lane 1.064x -> 0.984x of 7zz)
closed 2026-12-09T01:40:56Z JackDanger/xzippy#21 audit(confidence): the vendor-floor receipt — 7-Zip c/asm + xz 5.6.x, decode+encode
closed 2026-12-09T05:12:06Z JackDanger/xzippy#22 study(decode-fanout): the single-folder decode empty row is NO-GO — chunk density width=1, walls tie 7zz -mmt=1/2/4
closed 2026-12-05T02:41:43Z JackDanger/gzippy#490 perf(deflate64): table-driven decoder, output-is-window — 2.3-5.0x faster decode
closed 2026-12-09T01:59:26Z JackDanger/gzippy#494 audit(confidence): competitor grid harness — zlib 1.3.1 + miniz vendored, one-process matched-settings bench
closed 2026-12-05T02:26:44Z JackDanger/bzippy2#2 perf: native BZip2 decoder, 1.37x -> 0.83x of 7zz decode wall
closed 2026-12-09T01:42:03Z JackDanger/bzippy2#4 audit: confidence grid vs bzip2 C, bzip3, 7-Zip, libarchive (encode + decode)
closed 2026-12-09T01:43:39Z JackDanger/pippyzippy#1 perf: FFI-anchor PPMd7 alignment round (model reset at C parity 0.32ms; encode walk buffered-emit hop; census rows)
closed 2026-12-09T01:43:46Z JackDanger/pippyzippy#2 audit: per-competitor PPMd7 confidence grid — ours <= C decode geomean, encode residual + NO-GO ledger
closed 2026-12-09T05:17:44Z JackDanger/pippyzippy#3 perf: slice-guarded range decoder for ppmd7
closed 2026-12-05T04:15:52Z JackDanger/jumpzippy#1 perf(x86): native single-pass BCJ x86 transform (F50 decode wall)
closed 2026-12-08T00:56:44Z JackDanger/jumpzippy#2 perf: 7-Zip C FFI anchor + all six BCJ transforms native (each section <= C)
closed 2026-12-09T01:31:01Z JackDanger/jumpzippy#4 bench(ffi-anchor): confidence audit vs xz 5.6 — all 144 grid rows ours-under
closed 2026-12-09T01:40:51Z JackDanger/deltazippy#1 audit(deltazippy): ffi-anchor competitor grid — every row ours-under
closed 2026-12-09T01:40:59Z JackDanger/lockzippy#4 perf: confidence audit receipt — zero-copy CBC paths, vendored C oracles
closed 2026-12-09T05:29:36Z JackDanger/lockzippy#5 perf: CBC-encrypt reaches the OpenSSL armv8 serial-chain band — additive HotCbc256 folded fast path (grid3 receipt)
open UNMERGED JackDanger/aeszippy#2 rename: lockzippy → aeszippy
closed 2026-12-05T02:15:33Z JackDanger/aeszippy#3 perf(aarch64): runtime ARMv8 AES+SHA2 via aes 0.9 / sha2 0.11 (AES lane 1.79x -> 1.07x of 7zz)
```

### T1/B battery (CHECK 1.1–1.2, `python3 study/recompute.py <census>` — the row lines)

```
census-v28-codec-fixround.jsonl  statuses:{'ok': 792}
  decode                       n= 12 geo=1.0106 min=0.9070 max=1.0967
  decode_aes_lzma2             n= 12 geo=1.0693 min=0.9908 max=1.2883
  decode_chain_arm             n= 12 geo=1.0155 min=0.9377 max=1.1542
  decode_chain_bcj             n= 12 geo=0.9251 min=0.6636 max=1.0500
  decode_lzma                  n= 12 geo=1.1062 min=0.9876 max=1.7634
  decode_ppmd                  n= 12 geo=0.9353 min=0.8479 max=1.0141
  encode                       n= 12 geo=1.2701 min=1.1138 max=1.8404
  encode_aes_lzma2             n= 12 geo=1.2760 min=1.1220 max=1.8628
  encode_chain_arm             n= 12 geo=1.2838 min=1.1505 max=1.7881
  encode_chain_bcj             n= 12 geo=1.2576 min=1.1380 max=1.8672
  encode_lzma                  n= 12 geo=0.6082 min=0.3159 max=1.2178
  encode_ppmd                  n= 12 geo=1.0011 min=0.9428 max=1.0948
  x                            n= 12 geo=1.0526 …
  x_aes_lzma2                  n= 12 geo=1.0782 …   x_chain_arm n= 12 geo=1.1126
  x_chain_bcj                  n= 12 geo=0.9925 …   x_lzma 1.0879 …  x_ppmd 0.9631 …
  ---- method B (footnote literal, one ratio per lane, last row wins):
    decode           ratio=0.9894  member=squishy/winexe.exe/5 t=1
    decode_aes_lzma2 ratio=1.0461  member=squishy/winexe.exe/5 t=1
    decode_chain_arm ratio=1.0110  member=squishy/winexe.exe/5 t=1
    decode_chain_bcj ratio=1.0010  member=squishy/winexe.exe/5 t=1
    decode_lzma      ratio=1.0435  member=squishy/winexe.exe/5 t=1
    decode_ppmd      ratio=0.9186  member=squishy/winexe.exe/5 t=1
    encode           ratio=1.3336  ... encode_aes_lzma2 1.3796
    encode_chain_arm ratio=1.3806  ... encode_chain_bcj 1.3321
    encode_lzma      ratio=0.5686  ... encode_ppmd 1.0288
    x                ratio=1.0480  ... x_aes_lzma2 1.0619, x_chain_arm 1.0579,
                       x_chain_bcj 0.9941, x_lzma 1.0552, x_ppmd 1.0174
```

(v24 T1/B values in CHECK 1.2's table come from the same command against
census-v24-corrected-rank.jsonl; full output saved in /tmp/adv-ledger/ during
the sweep via study/collect.sh.)

### report.py regression run (CHECK 1.3, the diff loop)

```
receipt-v19-codec-breadth: receipt=29 render=29 wall_line_diffs=0
receipt-v20-chain-lanes:   receipt=41 render=41 wall_line_diffs=0
receipt-v20b-aes…: 0  receipt-v20c…: 0  receipt-v20d…: 0  receipt-v20e…: 0  receipt-v20f…: 0
receipt-v21-baseline:      receipt=43 render=43 wall_line_diffs=0
receipt-v22a…: 0  receipt-v22b…: 0  receipt-v23…: 0  receipt-v23a…: 0
receipt-v24-corrected-rank: receipt=0 render=43   (hand table; see 1.2/1.3b/1.4-class rows)
receipt-v25…: 0  receipt-v25b…: 0  receipt-v26…: 0  receipt-v27…: 0
receipt-v28-codec-fixround: receipt=0 render=23   (hand table; this is CHECK 1.1's HIT)
member-row pass over the same pairs: 0 diffs on every v19–v27 receipt.
```

### Digests

```
$ sha256sum fuzz/crashes/fuzz_lzma_stream_unsized_walk_unbounded_alloc_01.bin
1ec8bc62680e1ab1…  fuzz/crashes/fuzz_lzma_stream_unsized_walk_unbounded_alloc_01.bin
$ git cat-file -t 4c9d082e
no commit 4c9d082e   (it is the corpora MANIFEST sha, not a commit:
                      corpora/squishy/MANIFEST.json:191
                      "sha256": "4c9d082ee20f0d9e44881ac4e92adf765efc314d82103c53d7f576bd78dc5761")
```

### crates.io ecology checks (CHECK 4)

```
zlib-rs:        exists, newest/max_stable 0.6.9, created 2024-02-23
libbz2-rs-sys:  exists, 0.2.7, created 2024-12-04
aws-lc-rs:      exists, 1.19.0, created 2023-04-11
ring:           exists, 0.17.14, created 2016-08-15
ppmd-rs:        404
cmp_leftpad:    404
lzma-rs:        exists, 0.3.0 (2018-01-07) — staged by lazippy#24
```

## Verdict

The standing claim ("every standing-table row reproduces from its own
census-*.jsonl") is **false on main today (`893beef`) for the family's
newest standing battery and two reconciliation cells**:

- **CHECK 1.1/1.2 (NEW, F60 class):** receipt-v28-codec-fixround.md's
  standing table — the table STATUS.md's current-focus paragraph quotes and
  the merge commit b1f954c/#94 installed as the "standing receipt" — carries
  single-member (`squishy/winexe.exe`) readings where its own file's strict
  t=1 medians (and the repo tool's best-7zz aggregate) disagree on 8 of 10
  rows, including the headline "lzma2 base ours-under 0.989" (file: 1.011
  T1 / 1.02 best-7zz) and the "every decode lane at-or-under parity
  (0.92–1.05)" interpretation (file: lzma2 1.011, lzma raw 1.106, aes 1.069
  — outside the band). Its "v24 row" history column adds 7 more
  single-member cells that also contradict receipt-v24's own committed
  table.
- **CHECK 1.3b (NEW):** "Sizes: lzma2 0.987" in receipt-v23 and receipt-v24
  (both files: 0.9941).
- **CHECK 3 (NEW disagreement-after-flags):** LANE_AGREEMENT.md's bzip2
  census cell (0.884, labeled strict-t1) still disagrees with the overseer's
  own recomputation (0.863) — two standing receipts, same lane, same
  method label — plus the unflagged delta cell (1.134 vs 1.148) and the
  unreproducing "re-read at v28: 1.082" leg (file: 1.106).
- **CHECK 2 (PASS):** every PR/commit/digest/version citation resolves; one
  wording nit (the "same content as a9f5aa1 tree" phrase spans one non-src
  file).
- **CHECK 4 (no NEW find):** all eight audit inventories stage their
  strongest-known competitor classes; the only miss is the
  overseer-receipted gz deflate64 CDeflate64 leg, still unrepaired upstream
  (carried, not new); same-class crates (zlib-rs, aws-lc-rs, ring) verified
  by crates.io existence/date checks and classified.

Everything else checked reproduces: every report.py-generated receipt row
v19–v27 (45 numeric lines + member tables), the F61 t-cell table, the
threadscal bands, the current-focus runner quotes, and the v26/v27/v25
3-dp quotes. The decode-side *member rows* in the v28 census are faithful
(the 792-row file is clean, all lanes byte-identical-status ok); the
standing-table taint is purely in the aggregation step that produced the
receipt.

Errata required (beyond annotation): re-write receipt-v28's table, its
"v24 row" column, the "How this reads" interpretation band, STATUS.md's
current-focus v28 clause, LANE_AGREEMENT.md's bzip2/delta/lzma census
cells, and the two "lzma2 0.987" size cells — all from
`study/recompute.py` output, per the family's own standing rule ("a
receipt table may not carry a lane that its own JSONL does not recompute
to"). Opened as `adversarial(errata): …` per the sweep brief.
