# Round-53 close — the dir/file type-word laws + real symlink landings (R53-B1..B4)

## Fix

Squash `1fb2c01` (PR #274, 6/6 CI green — re-delivered after the first false
report; this close's own delivery-discipline receipt):

- **R53-B3 headline — symlink members land as REAL links** on every extract
  route (x/e/-f/pairs-fallback/streamed); a safe relative target creates a
  real symlink; the dangerous targets (absolute, ../-leading) carry both
  builds' refusal law ("Dangerous link path was ignored", the raid rc law):
  the path-escape hole is closed WITH the landing (never one without the
  other).
- **R53-B1/R53-B2 — the type-word laws land three-way**: DIR type → owner
  rwx add (dir entries AND dir-typed FILES both); REG type → stored mode
  verbatim (a REG-typed 0555 dir lands 555 rows-for-row with both 7zz
  builds — the inner-file write face then behaves identically); the
  other-type members → no chmod at all.
- **R53-B4** — a bad-reparse member (0xffffffff) surfaces the "Incorrect
  reparse stream" face (rc parity rides the worried law that both builds
  print with their rc; ours now reports the same face).

My own face checks at the branch build: c1_ftype, c2_dtype and c5_nest have
mode/type grids IDENTICAL to both 7zz builds (d_reg0 = 0; d_reg644 = 644
verbatim; f_dir644 = 744; f_dir0 = 700; other-type = 644 no-chmod; a symlink
member lands as a real 777 link), all three at umask 022. One rc nuance
banked for the next re-break: the c5 inner-file-write refusal exits rc 1 on
ours vs rc 2 on theirs (shapes identical) — the un-landable-file rc law, not
a shape face.

## This close's receipt — merged main 1fb2c01

`zfleet probe --rows all` at `1fb2c01`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-1fb2c01-1797963054`, digest
`0dc8624ab2071a1b`). The lane's pre-merge receipt rode the PR
(`zfleet-DL-04ed847-1797962023`, digest `6ab3f175e7553572`).
