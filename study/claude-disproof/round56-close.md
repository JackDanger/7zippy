# Round-56 close — the reparse/alignment/WSL/cutoff/order laws (R56-B1..B6)

## Fix

Squash `56c3736` (PR #283, 6/6 CI green — one pass over the six classes:

- **R56-B1** the reparse alignment law (odd target/display offsets = the
  reparse-error face + the raw bytes land)
- **R56-B2** the flags-0 absolute law (`<OUT>/tgt` absolute landing) and the
  junction tag
- **R56-B3** the WSL tag (0xA000001D) rides the link landing with the
  cut-at-NUL + dangerous faces
- **R56-B4** the 4096-byte cutoff (both engines sit the boundary at 4096; the
  landed bytes side is fs-independent, the below-cut link face rides the
  fs-capability probe — the CI-fight receipt of this close)
- **R56-B5** the through-landed-link chains land 23-writes-through (the
  deterministic build the sonnet's rows pick), the c5-our-rc law stays
  deliberate
- **R56-B6** the replace-prompt ordering rides the per-member walk.

My own craft sweep at the branch build: 74/76 shape-identical (the 2
"DIFF" rows = my harness's own absolute-path roots in the ABS-law compare —
the same law both engines), plus the R55 32-craft regression sweep green.

## This close's receipt — merged main 56c3736

`zfleet probe --rows all` at `56c3736`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-56c3736-1797987336`, digest
`f42dc53c4bd49ad7`).
