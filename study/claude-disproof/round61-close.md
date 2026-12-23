# Round-61 close — the ABS-join law + the parent-family faces (R61-B1/B2/B4/B5; B3 banked partial)

## Fix

Squash `b3bfa4b` (PR #298, 6/6 CI green):

- **R61-B1** the ABS joins deletes '.' simply and pops trailing empties AND
  one name on '..' — `a\\..\a` lands `OUT/a` rows-for-row with z23.
- **R61-B2** `a\\\.\.` lands `OUT/a//` (the empty kept, the dot folded onto
  the empties) rows-for-row with z23.
- **R61-B4** a file member followed by its child refuses the child
  per-member and keeps the FILE (the real 7zz-authored rn archive
  reproduced: ours keeps `n` and `z` rc 0 lands matching 23.01's rc 2
  tree, the rc rides the banked rule).
- **R61-B5** the fatal-stop faces keep going and land the later member.
- **R61-B3 banked partial** — the mkdirat-before-symlinkat ordering face is
  the one left open (the receipt records the lane's partial r58-counterpart
  landing); the next re-break gets to weigh it.

My own face checks at the branch build: b1_top_jn_dblup (single name-join),
b2_top_jn_tripdot (kept empty `OUT/a//`), b4_plain_top + b4_real_rn_ns
(the file kept, the child refused) — all rows identical to 7zz within the
banked rc law.

## This close's receipt — merged main b3bfa4b

## This close's receipt — fix61 lane tip

`zfleet probe --rows all` at `36c142e` (p19 rebuilt detached at the
pushed fix61 tip): 9/9 rows `counts=[0]` with `a4_compound [23, 3, 3,
1760]` (trio `zfleet-DL-36c142e-1798027589`, digest `aaf0cd8956db5f8b`,
banked at docs/board/fleet-receipts/).

## Gates

- fmt/clippy -D warnings clean; battery 414/0/2 (lib 413 + the doc
  test); m1 diff-0 vs the round-50 golden; cap diff-0; dmx diff-0
  150/150;
- the oo differential vs the fix60-tip build (their receipt's own
  binary ead7915b…): 8868 faces, 3 movers on ONE archive (B_xd_x) =
  ours-new lands z23's exact tree `x/_` (z23 measured the same tree rc
  2; the fix60 build was MISSING x/_) — an improvement mover, every
  other archive untouched.
