# Round-47 break — the extraction-parity re-break ledger (R47-B1/B2)

## What round-47 claimed

Two name-decode defect classes, both measured in the round-46 sonnet re-break, fixed
in one pass with a byte-name migration:

- **R47-B1 (lone surrogate)** — one lone UTF-16 surrogate in any member name made
  `String::from_utf16` at the name-table decode refuse the WHOLE archive
  (`x/e/t/l` rc 1; 7zz both builds `t` rc 0). Fix: lossless UTF-16LE name-table
  decode — every member name is decoded independently, lone surrogates ride the
  3-byte WTF-8 form their 7zz-on-Linux writer emits on disk (U+D800 → ED A0 80).
  `src/container/header.rs` `decode_utf16_lossless_blocks` + `push_wtf8_codepoint`.
- **R47-B2 (EF band)** — 7zz-on-Linux escapes each non-UTF-8 name byte at encode
  as U+EF00+byte (band U+EF80..U+EFFF) and un-escapes the band back to the raw
  byte UNCONDITIONALLY at extract. Ours wrote the band as UTF-8, so member
  `c\xFFd` landed `c\xEE\xBF\xBFd`. Fix: `unescape_ef_band` applied to the
  ESTABLISHED name before every filesystem consumer (guards, path mapping,
  creation); the write side re-escapes raw-byte args (`OsStr::from_bytes` /
  `args_os()` intake — plain `env::args()` panics on invalid-UTF-8 argv).

## The mover review (independent, this close)

The wide differential (3810 faces, script `/tmp/rb47/oo47.sh`, NEW = fix47 build,
OLD = round-45-era binary `/tmp/rb45bin`) found 102 movers. Every mover face was
re-measured vs BOTH 7zz builds with a fresh harness (`/tmp/rb47/check_movers.py`,
17 fixtures × {x,e} × {none,S,SDIR} = 102 faces):

```
faces=102 ok=78 mismatch=24
```

All 24 mismatches are mode-bits only (`664` vs `644`) explained by harness umask:
under the standing umask 022 AND under 077 the landed modes are identical
(`644` / `600` resp.; probe `/tmp/rb47/mode_*`). So every reached face satisfies
**paths + types + contents + rc-class identical to both 7zz builds**, including
the surrogate fixtures flipping rc 1→0 (`invalid UTF-16LE in Name property` gone)
with `s`/`sub/s/inner`/`E` craft shapes preserved.

## Independent face probes (this close)

- `t` faces on `r47_sur.7z`, `r47_sur2.7z`: rc 0 on ours AND both 7zz builds.
- `l` faces on all six `r47_*` fixtures: same member names, same counts as 7zz
  (full-stdout digests are NOT a face — column formats differ per engine).

## R48 candidates (measured, not assumed)

- **R48-B1 (landed modes, umask-002 face)** — our extractor never applies the
  archive's stored unix attrs; it opens files 0666&~umask. 7zz applies the stored
  attr mask. Identical at umask 022 and 077 for a 644-stored member (both `644`
  and `600`), diverges at 002: ours `664`, 7zz `644`
  (probe: `bs/b3.7z e none` under umask 002/022/077). The standing convention
  (umask 022) can never see it. Closing needs a crafted member whose stored mode
  is not 644 (600/777) + a umask-002 face, then an attrs-apply path.
- **Write-side re-escape round-trip** — covered by the r47 gate row's `a`-side
  faces; the sonnet re-break should byte-compare OUR `a` archive vs 7zz's for the
  same raw-byte tree and a→x→a stability.

## Standing battery (post-merge, this close)

Run after the fix47 merge, at merged main: `ZFLEET_LANE=.../7zippy-p19
python3 -I scripts/fleet/zfleet probe --rows all` — expect every standing row
`counts=[0]` plus `a4_compound [23, 3, 3, 1760]`. Receipt trio banked at
`docs/board/fleet-receipts/` (see the close PR).

## Verdict

PROVEN-DONE for the round-47 extraction-parity face (pending the sonnet re-break):
the lone-surrogate archive no longer refuses as a whole (t rc 0 + x/e land the
clean members both ways), and the EF-band member lands its RAW filesystem bytes
on every route — measured row-for-row vs both 7zz builds by the lane's own
battery, by my mover re-measure (102/102 shape+rc parity), and by the merged
main's standing battery (9/9, a4 [23,3,3,1760]).

Facts banked THIS close beyond the lane's own claims:

- The post-rebase fix lands as squash 3a5edfd (PR #259, 6/6 checks incl. macos).
- The FIRST macos CI row surfaced a NEW measured defect class (R49-B1): on a
  filesystem that refuses the invalid-UTF-8 names (macos APFS, EILSEQ 92)
  7zz STILL LANDS the raw-name member (its own landing-name form) while ours
  skips it with the per-member skip message. Our landed set is contained in
  the oracle's on that face (the leak law holds), but the set-parity does not
  hold outside Linux. The r47 row's cannot-land branch receipts both sets in
  the CI log (the sonnet re-break should try to name our landing bytes' gap
  from those receipts; the fix round rides PR #3xx after the r48 attrs fix).

- The SONNET RE-BREAK came back **BROKEN — three new classes beside the fix**
  (the fix itself holds on every face it ran; `study/claude-disproof/round47-rebreak.md`
  banked verbatim): R49-B1 the same-destination guard keys lossy `U+FFFD`
  renders (cli.rs:2067 + :2838/:2917) so two distinct raw names collapse to
  one destination and the WHOLE extract refuses (7zz lands both, rc 0);
  R49-B2 the CLI argument paths stay band-escaped (the archive arg, `-o`
  out-dir and `a`'s output never un-escape: `x p\xFF.7z` refuses while 7zz
  opens it); R49-B3 the a-face's band FOLD collides a band-named file
  (`c\xEE\xBF\xBFd` — valid UTF-8 that folds to byte FF) with a real
  raw-byte neighbor and archives the WRONG FILE'S BYTES for both members at
  rc 0 — silent data loss, the highest-priority class of the lot.
  - Its Face 5 (the stored-mode divergence for FILES at every umask) IS the
    in-flight round-48 (the attrs fix riding PR #260) — no duplicate round.
  - Its R49-B1-refused-names probe (a strict-UTF-8 ext4 loop image with
    sudo, then deleted): BOTH engines skip identically Linux-side (only the
    rc differs: theirs 2, ours 1, the standing convention) — so this
    close's macos cannot-land gap is NOT a Linux defect class; parked as a
    macos-7zz-build measurement, not a round.
