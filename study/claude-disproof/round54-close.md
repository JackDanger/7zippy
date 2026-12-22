# Round-54 close — the link-lander laws (R54-B1..B7)

## Fix

Squash `9d97184` (PR #277, 6/6 CI green — one pass over all seven classes):

- **R54-B1 (the data-loss class)** — the link lander rides the replace
  guards: an existing node at a link member's destination refuses like a
  regular member does (ours rc 1 / theirs prompt rc 255, the standing
  law-pair), the existing node stays untouched.
- **R54-B2..B7** — the dot-targets refusal, the raw-byte (non-UTF-8 and
  lone-surrogate reparse) target decode through the lossless path, the
  reparse backslash conversion law, and the cut-at-NUL law, and the
  link-type detection not requiring the 0x8000 flag (a no-flag link still
  lands a real link).

My own face checks at the branch build (the seven fixtures from the sonnet's
crafts, both engines, fresh dirs): all landed shapes identical — the raw
target `\xFF\xFE` link lands raw, the lone-surrogate reparse target lands
`t\xED\xB2\x80`, the reparse `sub\tgt` converts to `sub/tgt`, the NUL
target lands cut at `tg`, the no-flag link lands a real link, the dot
targets refuse with their refusal law (ours rc 1 / theirs rc 2 — the
banked deliberate rc rule), and the seeded collision keeps LIVE intact.

## This close's receipt — merged main 9d97184

`zfleet probe --rows all` at `9d97184`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-9d97184-1797970194`, digest
`820e051b92935fac`). The lane's pre-merge receipt rode the PR (the battery
407/0/2 + dmx 375/375 + the wide movers triple-checked).
