# Round-55 close — the stored-LINK decode + ordering refinements (R55-B1..B4)

## Fix

Round-55 M1-P-30 (this branch): all faces measured row-for-row on `7zz`
23 AND 25 first (the sonnet's rb55 crafts `s/mk55.py mk55b.py run55.sh`
+ their real `7zz a -snl ./.` archive), then implemented:

- **B1** — the DANGEROUS law refines to their rule: a target with NO
  REAL NAME in it is dangerous (`.`, `./`, `./.`, `.//`, `.//.`,
  `./././`, `.///`, the nested `././` and the real-snl `. /.` craft, both
  builds measured); `./tgt`, `././tgt`, `tgt/.`, `tgt/./` carry a real
  segment and LAND — the dot normalization rides `dangerous_stored_link`
  only (the exact-string checks are gone).
- **B2** — a NUL-LEADED target (`\0`, `\0abc`, `\0/etc`, `\0..`; the r54
  NUL cut leaves it EMPTY) rides their `Incorrect reparse stream` face
  with the member's RAW bytes landing as a regular file (ours pre-fix
  lost the bytes at rc 1); the en_nul0 nested face rides along.
- **B3** — a DAMAGED reparse buffer (one byte short, a cut second name,
  two extra bytes, a wrong length field — g11/j1/j2/j4/j5/j6) = the same
  invalid face + the raw data landing as a regular file. The decode now
  validates the length field against the stored data exactly
  (`data.len() == 8 + the declared total`) and the second (print) name's
  fit; ours pre-fix fabricated a real link rc 0 from each damaged buffer.
  The zero-substitute j11 face lands the raw bytes through the same
  empty-target law.
- **B4** — the stored-link SLOT ordering: a link member whose path a
  later member crosses lands AT ITS ENTRY POSITION on both builds
  (f11/c5/b4/r54_b8 measured row-for-row; ours pre-fix painted a real
  directory at the slot and the link always lost). The streamed prep
  skips members whose PROPER ANCESTORS ride a link slot (the fd-pool
  paint — f11's `p/c` member); the dir pre-pass never paints or chmods a
  slot a link member owns (the c5 seed-DIR face: the user's 775 dir
  stays 775 untouched on BOTH builds on the refused face — ours pre-fix
  chmodded it 755 BEFORE refusing); the dir-entry arm reaching a
  RUN-LANDED link slot refuses PER-MEMBER and the run continues (their
  c5 Sub-items face) while a user's pre-existing symlink keeps the r35
  whole-run law. The through-members' own opens ride the kernel's link
  resolution (b1/b2/r54_b8: the content lands inside the target dir =
  their z23 tree row-for-row; ours rc 0 like theirs).

## Gates

fmt/clippy `-D warnings` green; battery `cargo test --workspace`
409/0/2 (lib 408 + 1 doc-test; +1 = the new `r55_faces` row); m1 diff-0 vs the
round-50 golden; cap diff-0; dmx 375/375 OK. The oo differential vs the
merged-main `9d97184` binary: 5436 faces, 167 movers, every mover in the
named classes — the B1 dot-target refs (h_d3..h_d9/en_dotdot2/real_dot),
the B2 NUL-leaded set (i_n1/n2/n4/n5/n7/n8 + e_nul0/en_nul0 + e_dotdot2),
the B3 damaged set (g11/j1..j11 + c1..c6 row work), the B4 slot faces
(f11/c5/c4/b1..b6/r54_b8/d_through_safe) and the parent-paint restorals
(b_nested2's d/e dirs painting like theirs).

## This close's receipt — the fix lane tip (premerge)

`zfleet probe --rows all` at the fix55 lane tip `c73fd21`: 9/9 rows
`counts=[0]` with `a4_compound [23, 3, 3, 1760]` (trio
`zfleet-DL-c73fd21-1797975609`, digest `9561303e8854a962`).

## NOT COUNTED (the standing splits, banked with the re-break receipt)

Each residual face splits BETWEEN the two builds and ours matches one of
them: `a2_rep_reg` (a regular member over a live dest truncates on ours
at rc 0 while both builds prompt untouched — the pre-r36 family, NOT
part of the four classes; banked for its own class), the `c1..c3/c6`
duplicate-name faces (the standing intra-run refusal), `e_subupt`/
`en_subupt`/`g8_rp_mixed` (`sub/../tgt` — z23 lands the literal, z25
refuses; ours = z25), `f9/f10` (the round-42 whole-archive
unsafe-path/escape faces), `g1_rp_abs`/`g3_rp_junction` (the reparse
splits, ours = z23's dangerous face), and the store side (the
dangling-link a-face abort stays banked; ours has no `-snl`).
