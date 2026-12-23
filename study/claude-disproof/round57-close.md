# Round-57 close — the typed link faces finish (R57-B1+B2)

## Fix

Round-57 M1-P-32 (this branch): both classes measured row-for-row on
`7zz` 23 AND 25 first (their r57 crafts; their craft fixtures were
absent from the tree so ours ride the same generators with our own
shas — the sonnet's two pinned bytes matched ours exactly):

- **B1** — the EMPTY-target face is unix-TYPED ONLY: the windows
  (0xC) / junction (0x3) / WSL (0x1D) members whose decoded target
  comes out empty (the NUL-leading target, a name-at-buffer-end, an
  empty body, an empty WSL name) take the dangerous law like the
  builds' split: z23 prints `Dangerous link path was ignored : s : `
  (the empty tail) rc 2 with nothing at the path; z25 skips silently
  rc 0 — the standing one-build law banks ours = 23.01's face with the
  split noted. `StoredLinkFace::LinkUnix` carries the unix face so the
  r55-B2 empty law ("Incorrect reparse stream" + the raw bytes landing)
  stays on the unix-typed members while the windows faces move to the
  dangerous gate (the no-real-name rule fires with the empty target,
  the wording byte-exact).
- **B2** — the RELATIVE flag = the flags word EXACTLY 1: every other
  word (3/5/7/0x11/0x101/0x10001/0x80000001) lands the ABSOLUTE
  `<OUT>/<text>` face on both builds; ours pre-fix tested bit 0 and
  made those relative, with the nested face resolving `sub/tgt`. The
  predicate = `flags != 1` now; the r56 flags=0 faces hold.

## Gates

fmt/clippy `-D warnings` green; battery `cargo test --workspace`
411/0/2 (lib 410 + 1 doc-test; +1 = the new `r57_faces` row); m1 diff-0 vs the
round-50 golden; cap diff-0; dmx 150/150 OK (the 3-umask × 2-PRE
subset). The oo differential vs the merged-main `56c3736` binary:
6882 faces, 77 movers, every mover in the named classes (the B1
empty-face set incl. j11_zero_subst's windows empty-target + the B2
flag-word faces).

## This close's receipt — the fix lane tip (premerge)

`zfleet probe --rows all` at the fix57 lane tip `8424c53`: 9/9 rows
`counts=[0]` with `a4_compound [23, 3, 3, 1760]` (trio
`zfleet-DL-8424c53-1797992523`, digest `289f7cc443cee5d0`).

## NOT COUNTED (the standing notes, banked with the re-break receipt)

N1 the FILE-seed no-prompt overwrite (the pre-r36 family — ours
truncates rc 0, both builds prompt untouched); N2 the DIR-seed K4
refusal (pre-r33 same); N3 the `a/../b` inside-OUT WSL face (z23 lands
the literal, z25 refuses — ours = z25); the ctl_unix4096/nullead
FILE-seed rows (N1's own rows); and the tag-collision set (the
truncated 0x3/0xC tags keep the invalid faces both routes).
