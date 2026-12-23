# Round-62 close — the streaming-paint ordering + the lander ancestor paint (R62-B1/B2)

## Fix

The round-61 sonnet re-break (study PR #300) carried the r61-b3 face onto
the streaming route and added the dangerous-parent-slot class:

- (B1) the streaming prep's blind upfront parent paint is GATED on link
  slots: a member whose own mapped dest sits UNDER another member's
  LINK dest must not have its ancestor chain pre-painted at prep time —
  the streamed prep's upfront paint pre-created the link-member target
  `a` ahead of the `L -> a` symlinkat and turned the swapped `L/pwn`
  child's ENOENT refusal into a live-link write-through rc 0; theirs
  keeps only `a/x` (the child refused, the link landed dangling,
  the unaffected siblings land). The blocked member records the honest
  io-error line and rides the pairs fallback, whose writer paints the
  ancestors at the member's own write turn in entry order.
- (B2) the lander paints a member's own ancestors AT THE MEMBER'S TURN
  even when the landing then refuses dangerous — z23's row = the parent
  slot lands on its own (the DP placeholder); ours pre-62 left NOTHING
  where z23 = DP / z25 = FP, matching neither. z23's own `q` slot
  painted under the refused parent (`DP DP/q`) rides the same paint.
- THE R61-B3 PARTIAL IS RESOLVED: the r61_b3_unix/jn implied pins =
  z23's trees now (no `a/pwn`, the a/x lands), and the a58_m two-faces
  = z23's trees — the r61 close's honest NOT-COUNTED bank lifted, the
  `LawRefusal::Dangling` per-member momentum from r61 supplies the
  errno-2 wording.

## The differential

All SEVENTEEN sonnet pins tree-match z23 (`rc` rides the standing
ours-1-on-their-2 convention): the B1 nine + the B2 eight incl. the
random-chain `r62_b2_rnd60_0465` = z23's full arrow row (the
`OUT/L2/a//a` double-slash fold matching z23 byte-for-byte where z25
collapses to `a/a`).

## This close's receipt — the fix62 lane tip (commit 7e023ea, build 154a3167)

`zfleet probe --rows all`: **9/9 rows clean 0** with `a4_compound [23, 3,
3, 1760]` — receipt `zfleet-DL-7e023ea-1798039988.jsonl`, digest
`5173ab24a6852dd5` (the trio banked at docs/board/fleet-receipts/).

## Gates

- fmt/clippy `-D warnings` clean; battery **415/0/2** (lib 414 + doc test;
  +1 = the r62_faces row); the 21-face pin harness = z23's trees
  row-for-row (the 17 r62 pins + the r61_b3/cross-checks, abs-arrow
  faces normalized to `<OUT>`); the oo differential vs the fix61-tip
  build (088b1cde): 8,964 faces, 13 movers = the intents: 6x
  r61_b3_{unix,jn}_implied (the write-through face lifts onto the pairs
  route — no `a/pwn`, the ENOENT line, rc = ours-1 on their-2) + 7x
  a58_m_{jn,sym,unix,wsl}_two (the streamed prep's prescient dir paint
  recedes at the replace-abort faces — the tree = the pre-refuse state
  only; the r54-B1 typed-law abort convention holds). Note: the first
  two sweep runs measured STALE lane binaries (the oo62.sh header kept
  the r58/r57 bin_ours paths after the header rewrite missed) — the
  receipt cites the fourth run with the re-pinned NEW/OLD headers.
