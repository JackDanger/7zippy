# Round-61 close — the fitted '..' walk + the streaming parent/refusal laws (R61-B1/B2/B4/B5, B3 partial)

## Fix

The round-60 sonnet re-break (study PR #297) fitted 23.01's join at
2,552/2,552 rows. Ours adopts it verbatim:

- (B1) the '..' pop lifts the TRAILING EMPTY segments AND one name slot —
  `a\..\a` lands `<OUT>/a` (the r60 single-slot pop left
  `<OUT>/a/a` = ours matched neither);
- (B2) the '.' deletes SIMPLY, folding nothing (`a\\\.` = z23's landed
  arrow shape with the three separators intact; the r60 'folds with one
  adjacent cell' reading = the diff);
- (B4) a file member at a later member's parent path = the streamed
  prep's parent-paint refusal (the per-member honest line, ENOTDIR
  family) — the file keeps its bytes, the child refuses, never a
  conversion; `remove_stale_member_dir` gained the subtree guard (a dir
  holding another member's mapped dest skips the erasure per-member);
- (B5) the file-blocks-parent faces ride the per-member skip: the
  streamed prep's Dir-law removal failure and the pairs fallback's
  write failures record the honest line and keep going (the whole-run
  `cannot create dir` fatal recedes; the later siblings land);
- (B3 PARTIAL — honest bank): the Dangling law-kind IS in the tree (the
  inside-dangling parent chain = the errno-2 per-member ENOENT face,
  the outside-escape keeps the intent abort) and the pairs fallback
  rides it — but our streaming prep STILL paints the run's own link
  TARGET ahead of the symlinkat, so the `L -> a` + `L/pwn` child still
  writes through (ours rc 1-with-landing where both builds ENOENT-refuse
  rc 2). My blanket streamed-prep gate fixed the b3 faces but broke the
  STANDING r53-`sub`/b_nested2 pre-refuse ancestor-paint law (7zz keeps
  painting the refused member's own ancestors: z23's L1 face lands
  `OUT/sub`) — REVERTED. B3 rides the next measurement round NOT
  COUNTED; the row carries the bank.

## The differential

30 faces measured (16 r61 pins + 11 r60 pins + the 2 real `7zz a
-ms=off`+`rn` archives + the cross-checks r53_l1_links + b_nested2):
z23's TREES row-for-row, ZERO diffs. The r61_faces cargo row = B1 x3
+B2 x3 +B4 x3 +B5 x3 green; the B3 face carries the honest
NOT-COUNTED bank inside the row.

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
