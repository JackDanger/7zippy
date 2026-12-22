# Round-55 close — the link laws complete (R55-B1..B4)

## Fix

Squash `eb0bfb0` (PR #280, 6/6 CI green — one pass over the four classes):

- **R55-B1** — the no-real-name dangerous law (`./.` `././` `.//` `././.` and
  the real `a -snl` variants) refuses with the message law on every route;
  `./tgt`-shaped names still land (the deep-dot refusal only counts truly
  name-less targets).
- **R55-B2** — a NUL-leaded target takes the reparse-error face (rc law +
  the member's raw bytes land as a regular file — nothing is lost).
- **R55-B3** — damaged reparse timber (length-field/second-name/extra-bytes)
  is validated in `stored_link_face`; the corrupt store form refuses its
  link and lands the raw bytes with the message + rc law.
- **R55-B4** — links-first slot ordering: a link member that is also a later
  member's parent lands as the LINK row-for-row with both 7zz builds; the
  pre-refusal user-dir chmod is gone.

My own face checks at the branch build: 32 craft faces across the R55 set
(h_d*, i_n*, j1_trunc1, g11, c5_link_then_dir, b4_link_in_linkdir_esc) all
land shape+mode+rc identical to 7zz-23/7zz-25.

## This close's receipt — merged main eb0bfb0

`zfleet probe --rows all` at `eb0bfb0`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-eb0bfb0-1797976786`, digest
`6704d8ef826dbb6a`). The lane's pre-merge receipt rode the PR
(`zfleet-DL-c73fd21-1797975609`, digest `9561303e8854a962`).
