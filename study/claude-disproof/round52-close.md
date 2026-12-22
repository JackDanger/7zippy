# Round-52 close — the stored-attrs law completes (R52-B1..B4)

## Fix

Squash `acfa9a1` (PR #271, 6/6 CI green — one pass over all four classes:

- **B1 the type gate** — with the 0x8000 flag set, the stored mask applies
  ONLY when the stored type reads DIR or REG; anything else counts as no
  mode (both 7zz builds land 0666&~umask there) — the r51 overreach and the
  `-f` route's own rule both close.
- **B2 the 0777 mask** — special bits never survive extraction: both routes
  apply `& 0777`; a crafted 4755/2755/7755 grid AND the 7zz-a-crafted
  chmod-4755 real tree land 0755-with-no-suid like both 7zz builds
  (the setuid-from-archive face is gone).
- **B3 the READONLY mapping** — Windows attrs 0x01/0x21 without the unix
  flag map to 0400 (`444` at 022 / `400` at 077) rows-for-row with both
  builds.
- **B4 the -f fall-through** — `-f IDX` no longer refuses no-main-streams
  archives (plain x landed, both 7zz's x of the member fine); ours' -f
  rides the no-streams extract path now.

My own face checks at the branch build: all four craft fixtures match both
7zz builds (b1_notype 644-law; b2_special 755; b3_winro 444; b4_nostreams
lands via -f0 rc 0 where 7zz's CLI has no -f, its rc 7 = syntax, per the
standing N-note).

## This close's receipt — merged main acfa9a1

`zfleet probe --rows all` at `acfa9a1`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-acfa9a1-1797955166`, digest
`a0b737e1c78826c3`).
