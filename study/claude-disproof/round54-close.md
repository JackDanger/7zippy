# Round-54 close — the stored-LINK decode + landing faces (R54-B1..B7)

## Fix

Round-54 M1-P-29 (this branch): all seven faces measured row-for-row on
`7zz` 23 AND 25 first (the sonnet's `craft_t.py`/`craft_w.py`/`run.sh`
crafts + their real `7zz a -snl` archive), then implemented:

- **B1 (DATA LOSS)** — a link member landing where anything exists (a
  file, a dir, a link) REPLACED the user's node at rc 0 on ours while
  both builds prompt rc 255 and touch nothing. Two holes: the streamed
  target prep's `remove_stale_member_dir` deleted the empty user dir
  before the landing ever got asked, and the lander's own pre-fix
  surgery replaced a plain file. THE FIX: link-ish members skip the
  streamed target prep entirely (the parent-dir PAINT stays — 7zz
  paints the ancestor dirs pre-refuse, the b_nested2 face) and the
  landing refuses at the typed law `Cannot replace {dest} : the
  destination already exists : 7zz prompts for the replace; ours
  refuses non-interactively` (abort, the t6 shape). Measured on x, e
  and the `-f` probe face for all three PRE kinds — the user node stays
  byte-exact on ours (the file keeps `OLD\n`, the dir stays, the link
  keeps its target).
- **B2** — the bare dot targets (`.`, `./`, the nested `d/lf -> .`,
  the real snl's `ldot`/`ldotsl`, the reparse `.`) are the Dangerous
  refusal now (the gate compares the target bytes exactly); the landed
  set = the sibling members only, row-for-row with both builds.
- **B3** — the link target rides as RAW OS BYTES: the unix-flag face
  dropped its `from_utf8_lossy` (the `a_hi` `ff fe` face + the real
  archive's `lraw` land the exact bytes; ours pre-fix rendered
  U+FFFD ×2); the band un-escape discipline stays.
- **B4** — the reparse targets' backslashes convert to `/` BEFORE the
  laws (measured: `sub\tgt` lands `sub/tgt`; `..\esc` becomes `../esc`
  and is REFUSED — ours pre-fix kept the backslashes and landed both
  at rc 0).
- **B5** — the reparse target decodes LOSSLESSLY: a valid pair to its
  scalar (the measured 😀 face), a LONE surrogate to its 3-byte WTF-8
  shape (their `t\udc80` face = the `74 ed b2 80` link; ours pre-fix
  "Incorrect reparse stream" + the raw buffer as a regular file rc 1).
  `utf16le_lossless` rides the r47 `push_wtf8_codepoint` discipline
  (now `pub(crate)`).
- **B6** — the unix link TYPE BIT alone decides the landing
  (`stored_link_face` AND the pairs-route-forcing `has_stored_link`
  dropped the 0x8000 gate): a no-flag 0o120777 member lands a real
  link on both builds (ours pre-fix regular-filed it — the pre-r53
  shape); measured on x, e and `-f`.
- **B7** — the target CUTS at the first NUL, uniformly over both faces
  (their `tg\x00t` face lands the link `tg` at rc 0; ours symlink()
  failed rc 1 with "unexpected NUL").

## Gates

fmt/clippy `-D warnings` green; battery `cargo test --workspace`
408/0/2 (lib 407 + 1 doc-test; +1 = the new `r54_faces` row); dmx 150/150 OK
(the 3-umask × 2-PRE subset), cap diff-0 vs golden, m1 diff-0 vs the
round-50 golden. The oo differential vs the merged-main `138f2ce`
binary: 4500 faces, 60 movers, every mover in a named class — the B2/B3/B4/B5/B6/B7 face archives (a_dot/a_dotslashonly/a_nul/b_nested_dot/f_lnk_noflag/real/w_dot/w_lone/w_up at all seeds) and the two B1-abort landing shapes (d_through_safe/d_through_dot on x).

## This close's receipt — the fix lane tip (premerge)

`zfleet probe --rows all` at the fix54 lane tip `418e8b4`: 9/9 rows
`counts=[0]` with `a4_compound [23, 3, 3, 1760]` (trio
`zfleet-DL-418e8b4-1797968827`, digest `06cebc9840d98cf0`).

## NOT COUNTED (the standing splits, banked with the re-break receipt)

- `a_midup` (`a/../tgt`): z23 lands the LITERAL link, z25 refuses —
  ours keeps the refuse face (the dangerous law).
- `a_slashslash`/`a_slash`: ours = z23's dangerous refuse.
- `c_chain_rev`: only z25 refuses (link-via-link); ours = z23 both land.
- `w_junc` + `w_abs`/`w_rootrel`: ours = the ReparseErr landing per the
  r53 B4 face; z23 dangerous, z25 lands. The junction tag stays
  un-decoded (the builds disagree on their own faces).
- the duplicate-name `e_*` faces: the standing intra-run refusal
  (nothing lands) vs their rc-255 prompt with the first landed.
- the a-side store notes: ours `a` follows symlinks like plain `7zz a`,
  no `-snl`, and the dangling-link operand abort rides as the banked
  r51 pre-fix face (not reconciled this round).
- **B8** (the weaker deferred note): `d_through_safe` — z23 writes
  `ld/x` THROUGH the link (`sub/x`), z25 refuses the write and keeps
  the link; ours paints the parent dir, refuses the link at the typed
  law and `ld/x` rides unlanded. The through-link write is out of
  scope for a counted row.
