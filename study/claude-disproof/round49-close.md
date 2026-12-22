# Round-49 close — the name-decode INVERSE classes (R49-B1/B2/B3)

## Fix

Squash `546f764` (PR #263, 6/6 CI green after the salsa-503 reruns + two
macos row amendments):

- **R49-B3 (silent data loss at rc 0 — the top-priority class)** — closed:
  the a-face stores a fold-band char's name PER BYTE (U+EFFF's file, bytes
  EE BF BF, stores as EFEE EFBF EFBF — the measured 7zz layout) so the
  stored names are a byte bijection and no longer collide with the raw band
  byte's own member. My own face check at the branch build: the
  {six + c\xFFd + c\EE\BF\BFd} tree archives 3 members byte-exact on BOTH
  engines (11/3/10, landed names byte-identical).
- **R49-B1 (the lossy same-destination guard)** — the guard keys are the OS
  BYTES now (the intra-run key + the anti-sweep/dup-sight keys). My face
  check: both lossy-collapsing crafts land BOTH members, rc 0, byte-identical
  to both 7zz builds (r49_lossy_sur: ED A0 80 + ED B0 80;
  r49_lossy_ff_fe: FF + FE).
- **R49-B2 (the argv layer)** — parse_args consumes OsString; the archive
  name, `-o DIR`, a's inputs AND outputs keep the raw bytes; the argv
  band-escape is retired (the fold at the a intake was corrupting valid
  band-char names). My face checks: the raw-byte-named archive opens l/t/x
  rc 0; `a q\xFF.7z` writes the raw-byte name.

## The mid-round steer (measured before merge)

The first fix kept the SPLIT form raw but the ATTACHED inline form still
lost bytes (ours `-ooFF` created `o\xEF\xBF\xBD`; both 7zz builds create
`o\xFF`) — the inline value came from the lossy render. Closed in commit
9c73f72: the inline value slices the ORIGINAL OsString's own tail. Re-verified
at the pushed head: `-or\xFF` lands `r\xFF` raw on ours = 7zz.

## The CI-fight receipts (this close)

- The salsa.debian.org 503/502 outage broke the sibling checkout's p7zip
  submodule clone across three re-runs; the merged main's battery + my own
  face memories are unaffected (the failures were clone-side).
- Two macos leaks in the r49 row itself (both my steers/measures): the B1
  faces' hard Linux-law asserts (the cannot-land branches now run the leak
  law + receipt both sets in the CI log) and then the B2/B3 sub-blocks'
  raw-byte fixture pre-writes (the fs-capability gate wraps them; the
  row's Linux-law asserts stay strict).

## Standing battery at merged main f7136... 546f764

`zfleet probe --rows all` at `546f764`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-546f764-1797939467`, digest
`fd21faa0866b6c3b`). The lane's own pre-merge receipt rode the PR
(`zfleet-DL-50a0d16-1797931814`, digest `469a5dea4160658b`).
## The sonnet re-break verdict (BANKED, driving round-50)

**BROKEN — R50-B1** (new class beside the fix; banked verbatim in
`round49-rebreak.md`): the round-47 lossless decode regression at
`push_wtf8_codepoint` — a valid surrogate PAIR decodes to U+10000+ but
pushes through the 3-byte mask writer (emoji U+1F600 lands FF 98 80;
U+10FFFF aliases to U+FFFF = a different VALID name; two astral names
collide rc 1, the clean members lost; the realistic 𝕐野-name case
overwrites an unrelated live file at rc 0 where 7zz keeps LIVE and lands
the astral name beside it). Everything else the sonnet attacked held:
the round-49 store bijection across 22 name sets (128 band chars vs 128
raw bytes included), the anti under the band-named dirs, `-f` lossy
selections, the argv carriers, the r49 fixtures, l/t parity. Round-50 is
in the lane's hands.
