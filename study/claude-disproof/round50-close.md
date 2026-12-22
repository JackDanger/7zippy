# Round-50 close — the astral decode (R50-B1, the round-47 regression)

## Fix

Squash `98a7d16` (PR #265, 6/6 CI green — the landed-bytes faces in the r50 row
gate on the fs's raw-byte capability and the public docs stop linking the
private shaper; both are this close's CI-fight receipts): a VALID surrogate
pair now decodes to the standard 4-byte UTF-8 form; a LONE surrogate keeps its
3-byte WTF-8 shape. The astral names arrive row-for-row both ways
(F0 9F 98 80 / F4 8F BF BF / F0 90 80 80 / F0 B0 80 80); the aliased-U+FFFF
collision and the silent-live-overwrite alias class the re-break measured are
both closed. My independent face checks at the branch build: r50_emoji
(U+1F600+U+3F600), r50_astral_10ffff_vs_ffff and r50_miyage land byte-identical
to BOTH 7zz builds, rc 0.

## This close's receipt — merged main 98a7d16

`zfleet probe --rows all` at `98a7d16`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-98a7d16-1797944458`, digest
`90cdd748767d12d1`). The lane's own pre-merge receipt rode the PR
(`zfleet-DL-198bbc1-1797941511`).
