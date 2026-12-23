# Round-58 close — the link-target stored-bytes law + the in-OUT dot law (R58-B1/B2)

## Fix

Squash `29f6707` (PR #289, 6/6 CI green — the band-cap target face rides the
fs's symlink-target capability):

- **R58-B1** — the link TARGET text is NOT a member name: the stored bytes
  land as-is (the r54-conflated member-name un-escape no longer runs over
  the unix/WSL target text). The band chars in a real `7zz a -snl` target
  land stored; invalid bytes land raw.
- **R58-B2** — the `..` law = 23.01's target-local level counting: a `..`
  whose NET depth over the member's own dir prefix stays inside OUT LANDS;
  the true-escape faces keep the dangerous refusal + rc law.

My own face checks at the branch build: r58_b1_real_band_link +
r58_b1_unix_band1 (the links land the stored bytes `EE BE 80` / `74 FF FE`
identically to both engines), r58_b2_nest_unix_upsub + r58_b2_nest_sym1_inup
(rc 0, identical trees).

## This close's receipt — merged main 29f6707

`zfleet probe --rows all` at `29f6707`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-29f6707-1798005798`, digest
`2290f42263a752e1`).
