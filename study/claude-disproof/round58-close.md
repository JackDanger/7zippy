# Round-58 close — the stored-band link target + the '..' count law (R58-B1/B2)

## Fix

The stored link TARGET is not a member name: the unix arm
(`StoredLinkFace::LinkUnix(data)`) and the WSL arm ride the target bytes
RAW — the R54-B3 band un-escape applies to member names only (the windows
0xC reparse decode keeps its own fold; their windows faces already
matched). The '..' gate = 23.01's measured TARGET-LOCAL count
(`link_target_escapes_out`): the count of '..' components must be strictly
less than the count of real-name components in the target text —
`../sub/tgt` (1<2), `x/../tgt` (1<2) and the band `\x80/../tgt` land with
the stored text verbatim; `../tgt` (1>=1), `../esc` and
`sub/../../esc` (2>=1) refuse as the standing dangerous escapes. The
junction/flags0 ABS arrow normalizes lexically against the resolved OUT
(`x/../tgt` folds to `<OUT>/tgt`) and the ABS text leading with '..'
refuses ahead of the gate (their nested junction face). Ours pre-58
refused every '..' (matching neither build: z23 lands the link, z25 leaves
a 0-byte file) — the one-build law banks ours = z23.

Law note (also in the PR body): the dispatch's "count over the member's
dir prefix" phrasing would have landed the nested `../tgt` face where z23
refuses it exactly like its top face — the settled law is target-local,
matching z23 on every measured cell.

My own face checks at the fix58 build: r58_b1_unix_band_c3a9 (the link
bytes = `ee bf 83 ee be a9` on z23 AND ours), e_subupt + a_midup +
r58_b2_nest_unix_upsub (ours lands z23's exact tree incl. the links where
the r57 riding refused and matched neither build), r58_b1_wsl_band_cap
(4083 stored bytes = 1361 band triplets, under the 4096 cutoff).

## This close's receipt — fix58 lane tip 105ca31

`zfleet probe --rows all` at `105ca31` (p19 rebuilt detached at the pushed
fix58 tip): 9/9 rows `counts=[0]` with `a4_compound [23, 3, 3, 1760]`
(trio `zfleet-DL-105ca31-1798003063`, digest `520595e2b3d53cb5`, banked at
docs/board/fleet-receipts/).

## The oo differential

fix58 vs the r57-tip build (f787222 content, ours sha
`318bc9888159593e`): 8670 faces, diff 74 movers across 25 archives —
every mover inside the named classes:

- the B2 landing law: the sonnet's own a58_d_* crafts (nest/top x
  unix/sym0/sym1/wsl/jn x inup/upsub), the r57 dotdot-in family
  (a57_h8_wsl, a57_h8u_unix, a57_h8w_winsym), and the standing in-OUT
  splits the B2 law now owns — e_subupt, en_subupt, a_midup,
  g8_rp_mixed (banked pre-58 as ours = z25; now ours = z23 with the
  law, spot-verified row-for-row);
- the B1+B2 combo craft a58_b_unix_band80dotdot.

No other archive moved (the r57 empty-target faces stay at their r57
law; the first oo run with a stale pre-r57 binary flagged the r57
faces — a tooling wedge, re-run on the genuine r57 build).
