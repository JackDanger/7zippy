# Round-57 close — the empty-target + flags laws (R57-B1/B2)

## Fix

Squash `f787222` (PR #286, 6/6 CI green): the empty-target face SPLITS by
link type — the WINDOWS/junction/WSL empty faces take the dangerous law
(nothing lands at that path; ours refuses with its own rc per the banked
rule; the rc 1-vs-2 rides the deliberate rule) — and the relative-flag law
is EXACTLY 1 (any other odd word lands the OUT-absolute link rows-for-row
with both 7zz builds).

My own face checks at the branch build: r57_b1_wsl_empty/
r57_b1_sym_nullead (nothing lands at the empty-target path on ours = 7zz),
r57_b2_flags3 + r57_b2_flags80000001 (the ABSOLUTE OUT-absolute link law
identical on both engines).

## This close's receipt — merged main f787222

`zfleet probe --rows all` at `f787222`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-f787222-1797993681`, digest
`fa4f22eea1c8fdd7`). The lane's pre-merge receipt rode the PR
(`zfleet-DL-8424c53-1797992523`, digest `289f7cc443cee5d0`).
