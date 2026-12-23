# Round-60 close — the ABS-join separator law + the unix backslash law (R60-B1/B2)

## Fix

Squash `dce9726` (PR #295, 6/6 CI green — one pass over both classes plus the
macos CI fold (the process umask memoizes into a OnceLock so two concurrent
extracts can no longer race the two-instruction umask dance)):

- **R60-B1** — the ABS join keeps z23's empties + trailing separator (the dot
  folds, the `..` pops); `tgt\` lands `OUT/tgt/` and `a//` lands `OUT/a//`
  rows-for-row with 23 while staying r58-B2-law-compliant.
- **R60-B2** — the unix-typed link target lands AS-IS (no backslash refusal
  gate); the WSL form's `\`→`/` conversion law stays (ours matched z23
  there from the start).
- **The race folde** — `extract_umask` reads through a OnceLock initialized
  before any decode thread spawns; the macos parallel-extract flake closes.

My own craft sweep at the branch build: the r55/R56/R57/R58 carry-overs all
assume their face values; the three r55-sweep DIFF rows parse to 2
harness artifacts (my sweep compared each engine's own absolute-path roots
inside the ABS face) + 1 face where ours matches one of the split builds
per the standing one-build law.

## This close's receipt — merged main 3b1134a

`zfleet probe --rows all` at `3b1134a`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-3b1134a-1798018503`, digest
`57c53493fb80f9f2`).
