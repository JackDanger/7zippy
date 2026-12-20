# Round-25/26 re-break report (external adversarial review, report-only)

**Verdict: BROKEN, on one class: receipt identity for the comp16 standing row.** The decode claims all survived. No acceptance, rc split, name-set split or 7zz-vs-7zz split turned up in about 450 fresh cases. But the standing comp16 row as it stands now is **not** the row round 26 disposed. Four smaller receipt and tooling defects and one older CLI bug are listed below.

The repo is untouched (`git status`: only the pre-existing `ddfix/` and `mp/`; HEAD is `bffe0d2`). My scratch scripts and work dirs are under `/tmp/rb26`. My probe wrote its own receipt to `/tmp/fleet-tools/DL/` and rewrote `/tmp/e17/wc16` plus one `bad_*.7z`, which is what a probe always does.

## BROKEN

### B1. The comp16 "bad 1" is a different row from the one disposed
- **My probe:** `ZFLEET_LANE=…/7zippy-p19 python3 -I scripts/fleet/zfleet probe`
  - Receipt `/tmp/fleet-tools/DL/zfleet-DL-bffe0d2-1797732767.jsonl`, digest **`70cb55be0ed2e401`** (re-hashed: `sha256sum | cut -c1-16` = `70cb55be0ed2e401`).
  - pristine130 0, exh_lzma 0, exh_lzma2 0, exh_delta 0, patch512 0, props300 0, fork 0.
  - a4_compound `[23,3,3,1760]`.
  - comp16 `[11,1]`, `DONE cases 620 runs 1240 bad 1`.
- **Which row it is:** the MISMATCH line falls outside the receipt's 4000-char `stdout_tail`, so the receipt can't name it. The file the probe rewrote does:
  - `ls -la e17/`: `bad_11_12_flip483_x.7z` has mtime 02:13 (my probe). `bad_11_137_flip826_x.7z` is still at 01:09, from the `d1a40c2-1797728867` run.
  - The post-196 receipt (`9e3f5a6f74fcb12f`, 02:01) also left only `bad_11_12_flip483_x` behind (mtime 02:02 before my rerun).
  - The `1797730283` receipt that #196 cites (01:31) left no file of its own. By elimination its row was also `12_flip483`.
- **What `bad_11_12_flip483_x` is** (`7zz l -slt -ppw`): `Delta:4 LZMA:12:lc4:lp1:pb0 7zAES`, **Solid +**, `-mhe`, 5 members, failing member f4.
  - The disposed cell was nosolid BCJ+LZMA+AES. Nothing names this one: `grep -rE 'bad_11_12|flip483|flip452' study/ STATUS.md` → 0 hits.
- **Its faces** (`face.py … pw`):
  - 7zz 23.01 and 25.01: rc 2, `{f0:7, f1:320, f2:125, f3:0, f4:204}`, `Data Error in encrypted file. Wrong password? : f4`.
  - Ours: rc 1, f4 = **217**, wording `range coder stream-end state is not zero`.
  - The overlap is prefix-equal (`pref.py`: f4 23=204, o=217, common prefix equal).
  - So it sits in the D60 and D65 face families, but outside the round-26 receipt's named cell and outside its sweep (BCJ craft, nosolid only).
- **comp16 isn't deterministic,** so "bad 1" can't bank a row identity. The same binary `23c42d5066a594fc` produced all of these:
  - comp16 `[0]` in both dcb4162 receipts;
  - 670 cases / bad 1 (row 137) at 01:07;
  - 620 cases / bad 1 (row 12) at 01:31, 02:01 and 02:13.
  - The cause is that `mk()` draws data from `os.urandom`, which shifts `len(raw)`, which changes how much of the random stream `random.randint` consumes.

## Survived (with evidence)

### R25 closed: the final pack byte refuses
- **Grid** (`r25.py`): 7 fresh 7zz-authored `lzma:d=64k:eos=on -ms=on` families: 2-file text, 2-file random, 3-file mixed, a 25.01-authored archive, `-mhc=off`, `+BCJ`, `+ppw`.
  - Flips at pack[0], last, last-1, last-3, mid and signature byte 0, each XOR {01, 02, ff}.
  - Result: `TOTAL 133 flagged 0`.
- **Every `last@` flip:** rc23=2, rc25=2, rco=1, with ours' drain-fold wording `range coder stream-end state is not zero` (e.g. `eos2txt last@3064 ^01`).
- **The committed sweep,** run from a path-patched copy: `DONE cases 30 bad 0`.

### R25 standing: pristine archives stay ok
- All 7 pristine archives: rc 0 at all three tools, with identical file sets.

### R26 disposed cell (`bad_11_137_flip826_x`, pw=`pw`)
- **Re-run faces:**
  - 23 and 25: rc 2, `{f0:125, f1:0, f2:3933, f3:0}`.
  - Ours: rc 1, f2 4000.
  - Prefix-equal, which matches the receipt.
- **Pristine recovered** by un-flipping 826 with `^0x02` (`7zz t` → `Everything is Ok`).
- **32 neighbours** (`nb_run.py`), all classified rc parity / name-set parity / healthy members byte-identical: `SUMMARY outside-rows: 0`. The grid:
  - positions 825 and 827 × {02, 01, ff};
  - position 826 × {01, 80, ff};
  - a fresh rebuild of the same recipe;
  - f2 at ±1 KiB (5000 and 3000 bytes);
  - two passwords (`pw` and a long non-ASCII one), each at the receipted row's distance from the pack end (−38) and ±1;
  - pristine controls;
  - a foreign password on the bad row: both 7zz builds give `Cannot open encrypted archive` with zero files, and so does ours.
- **The committed sweep** (patched path): `DONE cases 24 bad 0`.

### D74-PW slate
- `r24d4_n4_receipt.py`: `36 rows, 0 rows outside their receipted class`.
- Three named rows, dumped verbatim:
  - `solid slot0 deflate keep=True`: 23 `(True,'UNSUP',[])`, ours the same.
  - `nosolid slot1 deflate64 keep=False`: 23 `(True,'DATA',[1,6800,7300])`, ours `(True,'DATA',[6800,7300])`. This is the FS class.
  - `nosolid slot2 aes keep=True`: 23 `(True,'PW',[])`, ours `(True,'-',[6800,7300])`. This is the PW class.

### Boundary hunt
- **Encrypted chains** (`hunt.py`): 141 rows, 0 outside.
  - Recipes: BCJ, Delta:4, LZMA2, ARM64 and 4-coder BCJ2, each +LZMA+AES; nosolid 8 members across 5 folders; solid `-ms=3f`; `-mhe=on`.
  - Flips in the first, middle and last folder at end-1, end-20 and mid, plus a foreign password.
  - The walk continues past the failed folder at 8 members exactly as in 7zz. Under a foreign password both tools land the 3 empties.
- **pw-less paths** (BCJ, eos, Delta solid, LZMA2, BCJ2): 89 rows, 0 outside.
  - My first pass flagged 51 rows, but that was my harness passing a bare `-p` to ours; see N1.

## Receipt and tooling defects (not decode breaks)
1. **The binary identity in the brief is wrong.** No receipt carries `ed63269746572f41` (grep finds nothing). Every receipt from dcb4162 through bffe0d2, mine included, carries `23c42d5066a594fc`. That is consistent with the code: bffe0d2's `src/cli.rs` hunk is inside `mod tests`, and xzippy#59 was already in the sibling working tree. But the receipt's `build` field doesn't record sibling-crate state.
2. **The committed sweeps can't run in the lane.** `scripts/r25eos_lastbyte.py` and `scripts/r26aes_flipwalk.py` hardcode `ROOT/vendor/bin/7zz`. `/vendor/` is gitignored, so both crash in p19 with `FileNotFoundError …/7zippy-p19/vendor/bin/7zz`, rc=1. The "bad 0" results only reproduce after patching that path.
3. **STATUS.md cites a receipt that doesn't exist:** `zfleet-DL-d1a40c2-17973548867.jsonl`. The real file is `…-1797728867`.
4. **Face (a) is mis-described,** and the R26 sweep's metric is weak:
   - Ours isn't always "full failing run (4000 of 4000)". For example 3969 vs 3939, 3919 vs 3910, and 217 of 320 on the 483 row. It's a prefix-equal tail over-delivery.
   - The sweep checks only 7zz-vs-7zz on its foreign-password half (12 of 24 cases).
   - It compares member counts only, not names or sizes.

## New finding, predates r25/r26
- **N1. A bare `-p` swallows the next argument** (`src/cli.rs:194`, `take_value("p", inline, &mut it)`).
  - `7zippy x -p -o$P/outO arc` → rc 0, 8 files in the cwd, 0 in outO.
  - `7zz x -y -p -o$P/outZ arc` → 0 files in the cwd, 8 in outZ.
  - The `-o` target is silently ignored and output goes to the cwd.
