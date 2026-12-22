# Round-46 close — the backslash-tail parity (R46-B1)

Status: **fix landed and verified; close probe green on both lanes** at
post-merge main `fe220185` (PR #257, squashed; the lane's item work was
two commits on `fix46`: the code `cfc0c6d` + the pre-push close receipt
`ec469868`).

## The class (the round-45 sonnet re-break, single NEW class)

The round-45 close fired the standing re-break
(`/tmp/sonnet-out/round45-rebreak.md`, banked in #256) and it came back
**BROKEN, one class**:

- **R46-B1** — the `e` route split file/anti tails on `\`
  (`safe_output_path`'s `stored.rsplit(['/', '\\'])`, and the
  std-components walk alongside): on `e` and `e -f`, ours mapped `x\.`,
  `x\`, `\.`, `.\.`, `\`, `p/x\.` all onto `OUT/_` and `a\q` onto `OUT/q`
  — overwriting/emptying live files at rc 0 where 7zz (both builds, ±
  `-y`) treats `\` as an ordinary NAME character and lands the literal
  name; the backslash ANTIS deleted the live literal files (`A_bs`,
  `A_aq`) where theirs keeps; the no-streams E face truncated `_=OLD` to
  0 bytes. Present since #206 (round 28); round 29 had measured only the
  x route and called it no-loss.

## The fix (one mapping law, every face measured row-for-row)

- `safe_output_path` splits on `/` ONLY: the tail takes `rsplit('/')`
  and the real-component walk is an explicit `stored.split('/')`
  (dot/empty skipped, `..` still refused) — `\` is an ordinary byte in a
  name on every route (e/x/`-f`/anti/no-streams).
- The K2 tail classes stay `/`-only (`x\.` is a file whose name includes
  the backslash, not a tail on the `_` node); `k2_file_tail_guard` and
  `is_dot_only_member` unchanged (they only know `/`).
- Backslash-name ANTIS realize at their LITERAL dest: absent = nothing,
  a live literal node = the standing `-y`-face delete rc 0 (theirs
  no-`-y` prompts rc 255) — the measured r38 anti convention at the
  standing rc after.

Verification the lane measured before the PR (the `/tmp/rb46` grids):
the rebreak's every cell row-for-row on BOTH 7zz builds (± `-y`) — seeds
kept, literal members land with their own bytes as FILES (not
placeholder dirs), antis realize literally, the a\b+b intra-run pair no
longer collides; and the full regression set: battery 399/0/2, the
r45/r44 K2 rows, M1-twelve/cap/dmx vs the pre-fix build diff=0, the wide
oo differential (3702 faces) whose 72 movers were EXACTLY the round-29
backslash crafts at their correct new shapes (zero other moves).
Receipt at `fix46` (`cfc0c6d`): 9/9 rows rc 0, a4 flat, digest
`26cddc4ed6756cd2` — banked
`docs/board/fleet-receipts/zfleet-DL-cfc0c6d-1797915122.{jsonl,md,sha}`.

## Receipts

- lane pre-merge probe (p19 @ `cfc0c6d`): 9/9 rows rc=0 ok, a4_compound
  `[23, 3, 3, 1760]` (digest `26cddc4ed6756cd2`).
- close probe (this workspace @ post-merge main `fe22018`): **9/9 rows
  rc=0 ok** (a4 flat) — trio banked at
  `docs/board/fleet-receipts/zfleet-DL-fe22018-1797916163.{jsonl,md,sha}`,
  digest `4fd3b7d1042f0bc6`.

## Standing set into round 47

The rounds 28-45 closes re-assert: the named round-44/45 cells, the
anti-collision lane, the intra-run doubles, the file-mode residue (the
umask-000 split, the standing residual), the K2 hoist intent shapes, dmx
375, the cap/kgrid DIFF0s, the 3702-face oo sweep, a4 1760 — all held.

Standing residuals (not counted, unchanged): plain members overwrite at
rc 0 (the `-y` convention; only the synthesized `_` alias refuses),
file-over-empty-preseeded-dir replaces at rc 0, keep-going rc2-vs-rc1,
the `..`-named e-route wording residual (strace-clean), the umask-000
file-mode split.

## Next in the standing loop

Fire the sonnet re-break against post-merge `fe22018` (the tracked
60-minute dispatch, `/tmp/sonnet-out/round46-rebreak.md`). On SURVIVED
the close merges and the standing budget flows to the next hole; on
BROKEN the next round opens on the new classes.
