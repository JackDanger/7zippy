# Round-59 close — the '..' walk law (R59-B1/B2, the r58 escape regression)

## Fix

Squash `7ef2938` (PR #292, 6/6 CI green): the `..` gate = 23.01's fitted
low-water WALK — order-aware (+1 per name, −1 per `..`), floored at the
member's own dir depth for the unix/sym1/WSL types and at 0 for the
flags0/junction types, landing only when it ends above the floor. The
r58-introduced escape faces (a `..` dipping below OUT now landed rc 0 on
ours) close; the true-escape forms keep the dangerous refusal + rc law.

My own pin checks at the branch build: all six r59 pin fixtures land
identical to 7zz-23 (the escape faces REFUSE rc class with the neighbors'
shapes intact — the landed `F644`/`D755` rows match).

## This close's receipt — merged main 7ef2938

`zfleet probe --rows all` at `7ef2938`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-7ef2938-1798011060`, digest
`95f92bbee8f2ab30`). The lane's pre-merge receipt rode the PR.
