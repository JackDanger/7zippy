# Round-51 close — the stored-zero attr mode (R51-B1)

## Fix

Squash `fea2a63` (PR #268, 6/6 CI green): a stored unix mode of 0 rides the
0x8000 flag and lands `000` like both 7zz builds — the streamed route stops
conflating stored-zero with attrs-absent; our single TWO-route disagreement
closes (the `-f` route had it right; the normal x/e route now folds the same
law). My own face check at the branch build: r51_si.7z lands mode `000` on
both members at x AND e on ours = 7zz-23 = 7zz-25.

## This close's receipt — merged main fea2a63

`zfleet probe --rows all` at `fea2a63`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-fea2a63-1797949090`, digest
`5ca1cafa2a5ed0ff`). The lane's pre-merge receipt rode the PR
(`zfleet-DL-0276815-1797947884`).
