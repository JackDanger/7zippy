# Round-60 close — the ABS-join text laws + the unix backslash faces (R60-B1/B2)

## Fix

(B1) The r58 ABS JOIN (junction/flags0) rode a components()-stack that
stripped the double separators AND any trailing one. z23 keeps the EMPTY
segments (`a//` → `<OUT>/a//`; r57 already kept it) and appends the
trailing (`tgt\` → `<OUT>/tgt/`); z25 collapses the doubles but keeps the
trailing; the pre-fix ours matched neither. The join is z23's TEXT law
now: only the '.' components fold (a dot collapses with ONE adjacent
separator cell — the dottrail face `tgt/./` lands `<OUT>/tgt/`) and the
'..' components pop (the dbl face `x\..\\tgt` pops `x`; the walk gate
runs first and already refused every floor below OUT, so the pop never
touches the base) while the EMPTY segments ride the arrow VERBATIM. The
tail-Empty pop of the unmeasured `a//../b` cell chose pop-the-slot
(documented; no pin constrains it).

(B2) The r54 backslash gate (`starts_with(b"\\")`) fired on UNIX-TYPED
targets where BOTH builds land the stored bytes rc 0 — `\tgt`, `\`,
`\..\..\etc`, `\\srv\share`, and the real `7zz a -snl` tree
(`r60_real_backslash.7z`, ordinary Linux links). The lead laws are
per-type: the absolute unix '/' target refuses on ANY type; the
leading-backslash refusal = the WINDOWS-form faces only (the WSL form
keeps the dangerous refusal — z23 converts `\`→`/` and walks, ours =
z23's stance; the 0xC/junction forms reach the gate already
backslash-converted) — the UNIX-typed form lands the stored bytes AS-IS
(backslash = an ordinary POSIX name char).

## THE MACOS-CI FOLD (the PR #294 CI blocker, rides this PR)

`extract_umask` memoized into a process-lifetime
`std::sync::OnceLock<Option<u32>>`: the first caller initializes (the
Linux /proc/self/status branch keeps first pick) and every later caller,
including two CONCURRENT extraction runs, reads the same value without
re-running the two-instruction `umask(0)`+restore window (a reader
landing inside the window recorded 000 → created 0666 where the other
ran 0644 — the r52-B3 macos flake). No behavior change: the post-fold
dmx re-run (the 25-arc × 3-umask no-attrs grid, PRE×2), m1 and cap
re-runs all diff-0 vs their standing goldens.

## The verifier rows

- The 11 sonnet pins (+ the real archive) = z23's exact tree/rc/arrow
  bytes on ours post-fix, row-for-row in my own sweep AND inside
  `r60_faces` (the B1 ×6 arrow-byte asserts incl. the dbl
  `<OUT>//tgt` EMPTY-slot landing; the B2 ×4 byte-exact landings + the
  real ×4 + the WSL split face).
- The r57/r58/r59 battery rows stay green (the walk-law + band faces
  do not regress).

## This close's receipt — fix60 lane tip fb974c0

`zfleet probe --rows all`: 9/9 rows `counts=[0]` with `a4_compound [23,
3, 3, 1760]` (trio `zfleet-DL-fb974c0-1798016478`, digest
`33ea8cc404c8771b`, banked at docs/board/fleet-receipts/).

## Gates

- fmt/clippy `-D warnings` clean; battery 414/0/2 (lib 413 + the doc
  test).
- m1 diff-0 vs the round-50 golden; cap diff-0; dmx diff-0 150/150.
- oo differential vs the fix59 build (the sonnet's receipt binary
  `c893af921b20df9b`): 8796 faces, ZERO movers — no tree shifted
  anywhere (the B1 join-arrow faces are text-level and ride the pins +
  the r60_faces row; the B2 faces ride the pin coverage; the sweep
  paths predate the rb60 crafts).
- Receipt honesty: the workspace battery's 414/0/2 ran on the tree
  before two behavior-neutral clippy tidies inside the round (a
  needless-return removal in the OnceLock init and a test-only unused
  var/byte-str lint in the r60 row) — the CI battery re-runs the exact
  tip.
