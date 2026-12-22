# Round-48 close — the stored-attr mode law (stored & ~umask)

## Fix

Squash `f71365a` (PR #260, 6/6 CI green incl. macos after the rebase onto
merged main): the extractor applies the archive's STORED unix attr mode to
every landed file — `stored & ~umask`, create-then-fchmod semantics, measured
row-for-row on both 7zz builds at umask 002 AND 022 AND 077 on x AND e —
guarded by the unix-attr flag 0x8000 so the no-attrs archives keep their
standing shape; the streamed fd-pool carry the mode, the first-open face
fchmods an existing node to it (the `-y`-overwrite law), and the a-face
STORES the kAttributes 0x15 layout 7zz writes (byte-identical re-encode for
the no-attrs fixtures, byte- and mode-exact round-trip for the attrs ones).
Fixtures `r48_{b3,modes,zero}.7z` committed with sha pins.

The lane's own pre-merge receipt rode the PR (`zfleet-DL-c1b4282-1797925206`,
9/9 + a4 1760 at the fix build).

## This close's receipt — merged main f71365a

`zfleet probe --rows all` at `f71365a`: 9/9 rows `counts=[0]` with
`a4_compound [23, 3, 3, 1760]` (trio `zfleet-DL-f71365a-1797928784`, digest
`ca76cd086b56a737`).

## The a-face fold collision (R49-B3) was measured BEFORE this fix landed

The sonnet re-break (banked in `round47-rebreak.md` + the verdict in
`round47-break.md`) found the a-face's band FOLD archiving the wrong file's
bytes at rc 0 when a band-named file sits next to a raw-byte neighbor. That
class predates the attrs round; it is round-49's top-priority job, riding
with R49-B1 (the lossy same-destination guard) and R49-B2 (the CLI argument
band-escape round). Round-49 is in the lane's hands.
