# Round-56 close — the reparse validation + the 4096 cutoff + the slot-order law (R56-B1..B6)

## Fix

Round-56 M1-P-31 (this branch): all faces measured row-for-row on `7zz`
23 AND 25 first (the sonnet's rb56 crafts + their real `7zz a -snl`
order controls), then implemented:

- **B1** — the reparse ALIGNMENT law: an odd target-name offset or an
  odd display-name offset = the `Incorrect reparse stream` invalid face
  + the member's raw bytes landing as a regular file (the r1/r2 faces;
  ours pre-fix fabricated a link). The odd name LENGTHS stay legal (the
  r12 face, both builds accepted the odd-length cut — ours matched
  already).
- **B2** — the flags=0 symlink and the JUNCTION tag (0xA0000003) laws:
  a ROOTLESS stored text (flags=0, or the junction — its body has no
  flags field) resolves against OUT: their landing = the ABSOLUTE
  `<OUT>/<text>` link row-for-row (r5/r5n/r8). The
  `\??\`-prefixed and already-absolute faces keep the standing
  dangerous law (ours matched 23.01 there).
- **B3** — the WSL tag (0xA000001D) parses like a symlink: the body =
  `[version u32] + the UTF-8 target`; r9 lands `s -> tgt`, the NUL cut
  rides (r9d → `tg`), the escape face refuses dangerous (r9b = z23's
  shape, nothing lands). The version != 2 keeps the invalid face.
- **B4** — the LINK-DATA cutoff: at ≥4096 bytes of stored data the
  member is NOT a link — the regular file lands at rc 0 like both
  builds (s1/s3/s4/r13 + the v_ pair). The exact continuations hold:
  4095 unix / 4092 windows bytes still land a link, 4096 lands a file
  (the v_rp_4092/4096 pair measured row-for-row), mine matched.
- **B5** — the SLOT-order law extends to the dir pre-pass: the fresh
  and pre-existing dir pre-pass runs only when the archive carries NO
  link slots — with slots the per-member walk owns the order. Their t2
  face: the a/b + a/b/c link members FAIL (the `r` dir is still absent
  at those entry positions), the later dir entries paint at their
  positions, and the file member's create-chain paints `r/b` + `r/b/c`
  THROUGH the `a` link and lands `r/b/c/x` (rc 0 = z23's tree
  row-for-row); ours pre-fix pre-painted `r` and landed a THIRD tree.
  The dir entries whose PROPER ANCESTORS ride a link slot never
  pre-paint (t4's `y/sub`, t5's `p/e`, t10's `a/b`/`a/b/c` — their dirs
  materialize THROUGH the landed link = z23's rc-0 tree row-for-row;
  ours pre-fix created the real folder and the link always lost).
- **B6** — the REPLACE face comes BEFORE the dangerous gate in the
  landing: their u3 face = the dir entry landed at `a`, then the link
  member `a -> ..` still prompts at the replace face — the run stops,
  `a/x` unlanded; ours pre-fix checked the dangerous gate first and
  grounded `a/x`. The replace refusal = the typed stop now.

The real-order controls (t4_real/u3_real) put the folder entries first
and match both builds row-for-row (the dirs take their entry positions;
the trailing link hits the replace face; ours matched both).

## Gates

fmt/clippy `-D warnings` green; battery `cargo test --workspace`
410/0/2 (lib 409 + 1 doc-test; +1 = the new `r56_faces` row); m1 diff-0 vs the
round-50 golden; cap diff-0; dmx 375/375 OK. The oo differential vs the
merged-main `eb0bfb0` baseline: 5946 faces, 74 movers, every mover in a
named class (the B1..B4 reparse/cutoff faces, the B5 slot-order t-chains
and the junction landing faces w_junc/g3).

## This close's receipt — the fix lane tip (premerge)

`zfleet probe --rows all` at the fix56 lane tip `d937614`: 9/9 rows
`counts=[0]` with `a4_compound [23, 3, 3, 1760]` (trio
`zfleet-DL-d937614-1797985209`, digest `96ff120ef87060db`).

## NOT COUNTED (the standing splits, banked with the re-break receipt)

Each residual face splits BETWEEN the two builds and ours matches one of
them: the `r6/r6b` \??\-prefix faces (ours = 23.01's dangerous face),
`g10_rp_abs_relflag`, `g4_rp_up2`, the `e/en_` dot-and-up families (z23
lands-the-literal vs z25 refuses), the `a2_rep_reg` regular-replace face
(the pre-r36 family, banked for its own class), the duplicate `c1..c6`
faces (the standing intra-run refusal), `f9/f10/f12` (the round-42
whole-archive faces), and the store side (the dangling-link a-face abort
stays banked; ours has no `-snl`).
