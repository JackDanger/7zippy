# Round-53 close — the type-word law + real symlink landings (R53-B1..B4)

## Fix

`04ed847` (this branch, round-53 M1-P-28): all four faces were measured
row-for-row on `7zz` 23 AND 25 first (the sonnet's `r53.sh`/`r53l.sh`
crafts + the real `7zz a -snl` archive), then implemented. One commit over
all four classes:

- **B1 the dir-type-word FILE face** — a FILE stored under a DIRECTORY
  type word takes the owner-rwx ADD at land (`0644→744`, `0→700`,
  `0500→700` on both builds; ours kept the stored value pre-fix).
  `stored_attr_mode`'s file branch: ty DIR → `(high|0o700)&0o777&~um`;
  ty REG stays the r52 verbatim law (incl. the r51 zero face); LNK/BLK/
  CHR/FIFO/no-type mean NO mode (the standing created shape); the
  flagless READONLY face keeps the r52 law.
- **B2 the dir-entry THREE-way type rule** — DIR type → owner-rwx add
  (the round-33 law); REG type → the stored mode VERBATIM (`d_reg644`
  lands 644, `d_reg0` lands 000); other/flagless → no chmod. The c5
  face extends the law to FRESH dirs: the REG-typed 0555 dir takes its
  mode in the pre-dir pre-pass (mkdir + apply at entry order BEFORE the
  member writes), so the inner member's open fails per-member — ours rc 1
  keep-going with the landed set row-for-row == theirs (theirs rc 2
  "Sub items Errors: 1"; the standing ours-rc convention).
- **B3 real symlink landings** — the unix-flag face (0x8000|S_IFLNK, the
  target text is the content) AND the Windows reparse face (0x400 flag,
  the 4-byte tag + the mount-point-style fields) land REAL symlinks via
  `symlink()` on `x` (the `has_stored_link` probe forces the pairs route
  so the fd-pool cannot pre-create a regular file at the link path), `e`,
  and the `-f` probe face. The dangerous-target refusal rides with them:
  an absolute or `..`-leading target prints
  `Dangerous link path was ignored : {name} : {target}` (their measured
  line, 7zz 23+25 both — the raw stored target text after the member
  name), the member is skipped, the run continues and exits at the error
  rc (theirs rc 2 / ours rc 1, the same landed set) — the path-escape
  hole closed.
- **B4 the bad-reparse face** — a reparse-word member with an
  unparseable/unknown buffer prints `Incorrect reparse stream` and the
  member's bytes STILL LAND raw (theirs rc 2 + `Sub items Errors: 1`;
  ours records the line and finishes rc 1).

My own face checks at the branch build: the c-grid, the link grid, the
snl tree, and the l1/l2/l3/l4 faces match both 7zz builds row-for-row on
x/e/-f; the dangerous wording rides their measured line now (the raw
target text in the tail).

## Gates

fmt/clippy `-D warnings` green; battery `cargo test --workspace`
407/0/2 (lib 406 + 1 doc-test; +1 = the new `r53_faces` row); dmx 375/375
OK; cap diff-0 vs golden; m1 diff-0 vs the round-50 golden. The oo
differential vs the merged-main `acfa9a1` binary: 4110 faces, 105 movers,
every mover in a named class — the r53 link/mode faces and the 12
unsafe-path-refusal faces where the fresh-dir pre-pass now materializes
the archive's SAFE dir entries in entry order BEFORE those runs' standing
refusal (both 7zz builds realize those dirs on the same archives; the
refusal itself — absolute/`..`-member paths — is the standing banked
boundary, unchanged rc/wording).

Fixtures r53_* committed with the sha pins in `corpora/SHA256SUMS`.

## This close's receipt — the fix lane tip `04ed847` (premerge)

`zfleet probe --rows all` at `04ed847`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio
`zfleet-DL-04ed847-1797962023`, digest `6ab3f175e7553572`).

## Banked for the next lane (r54)

The two a-side store faces from the banked round-52 re-break receipt:
ours `a` over a TREE refuses rc 1 (`Is a directory`) where both 7zz
builds archive the whole tree, and an unreadable operand aborts our whole
run where theirs warn-skip-continue (the a-side skip-warn law + the tree
walk). No round-53 faces remain open.
