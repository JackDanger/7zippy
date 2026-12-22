# Round-45 close — the K2 route wiring (R44-B1 + R44-B2), both classes

Status: **fix landed and verified; close probe green on both lanes** at
post-merge main `03ae66a` (PR #255, squashed; the lane's item work was
`d8f4906` on `fix45`, one commit, one PR).

## The round-44 sonnet re-break classes (what round-45 was for)

The round-44 close fired the standing adversarial re-break
(`/tmp/sonnet-out/round44-rebreak.md`, banked in #254) and it came back
**BROKEN** with exactly two classes, both #253 regressions on the same
K2 FILE-TAIL face:

- **B1** — the `-f IDX` face (`src/cli.rs:1933`) still gated with the old
  `is_dot_only_member` bare-dot predicate, so `-f 9` on the `./.`-family
  crafts (`r44_F_dsdx`, `r44_F_xdotx`, and the sonnet's own `B_xdd`
  (`x/./.`) / `B_pqd` (`p/q/.`) crafts) landed the member at the `_`
  alias node **overwriting a live `_=OLD` at rc 0** where 7zz (both
  builds, no `-y`) prompts at rc 255 with the file byte-exact. The
  non-`-f` twin on the same archive refused rc 1 correctly (#253's hoisted
  probe), so this was purely the one-face unwiring.
- **B2** — archives with **no stream region** (every member an empty
  file) never reach `extract_file_targets`: `cmd_extract`'s no-streams
  loop short-circuits before it, and `extract_file_targets`'s `Ok(None)`
  early return at `cli.rs:2686` sat ABOVE #253's hoisted K2 loop. The
  fallback loop used the old bare-dot predicate too, so every tail-class
  name (E_* crafts) **truncated the live `_=OLD` to 0 bytes at rc 0** on
  x and e.

## The fix (one realize per route, measured row-for-row)

- *(the `-f` face)* gate with `k2_file_tail_guard(&name) && dest.is_file()`
  — clear paths keep the rc-0 landing row-for-row.
- *(the no-streams loop)* its own hoisted K2 probe (skip is_dir/is_anti,
  refuse on the live mapped dest, identical wording) before its entry loop.
- *(the streamed route)* the probe hoist moved ABOVE the `Ok(None)`
  no-streams early return in `extract_file_targets`, so the no-streams
  shapes take the probe even on the derive route.

Verification the lane measured before the PR (the `/tmp/g45/{fix3,fix4}.txt`
diffs on the p19 build): **B1 all 9 seeded cells rc=1 with the seed
intact (`OLD|4`)** and the clear-path control landing `OUT/_` = `A\n` rc 0;
**B2 all 10 seeded cells rc=1 with the seed intact and a directory-walk
assertion that nothing else landed**; the streamed F controls (round-44's
own routed faces) still refuse, and the P3 clear-path control lands `nn0`
at rc 0 row-for-row. Both battery gates (`cargo test --workspace`,
full oo differential with the fixed scratch root, fmt/clippy, the lib
count 397) green on `fix45` before the push.

## Receipts

- lane pre-merge probe (p19 @ `d8f4906`): 9/9 rows rc=0 ok, a4_compound
  `[23, 3, 3, 1760]` — trio banked at
  `docs/board/fleet-receipts/zfleet-DL-d8f4906-1797911326.{jsonl,md,sha}`.
- close probe (this workspace @ post-merge main `03ae66a`): **9/9 rows
  rc=0 ok** (`pristine130/exh_lzma/exh_lzma2/exh_delta/patch512/comp16/
  props300/fork` all `[0]`; a4_compound flat at `[23, 3, 3, 1760]` —
  unchanged from the round-44 close) — trio banked at
  `docs/board/fleet-receipts/zfleet-DL-03ae66a-1797912515.{jsonl,md,sha}`,
  digest `95b84dbb4d621fe1`.

## What the closes re-assert (the standing set holds into round 45)

The round-44 close's stapled inventory survives the move: the named
round-44 cells, the anti-collision lane, the new tail names, the
intra-run doubles, the file-mode parity, the K2 hoist's intent shape,
dmx 375, the 3486-face tree diff and a4 1760 wide all held (the lane's
own grids: kgrid 269, capband DIFF0, dmx45 375 OK / 0 DIFF-SPLIT;
verified against both 7zz builds `/usr/local/bin/7zz` and
`7zippy/vendor/bin/7zz` with no `-y`, the standing convention).

## Standing residuals (not counted, unchanged)

Same list as the round-44 close: plain members overwrite at rc 0 (the
`-y` convention for ordinary names; only the synthesized `_` alias
refuses); file-over-empty-preseeded-dir replaces at rc 0; keep-going rc2
vs rc1; the `..`-named e-route misleading wording residual
(strace-clean, nothing deleted).

## Round-45 re-break verdict (fired against post-merge `03ae66a`)

The sonnet headless re-break returned **BROKEN, one NEW class** —
`/tmp/sonnet-out/round45-rebreak.md` (its own green probe: 8 rows at 0,
a4 `[23, 3, 3, 1760]`, digest `54bba1d65802e11d` in
`/tmp/fleet-tools/DL/zfleet-DL-03ae66a-1797913008.jsonl`; binary sha256
`c2662c557cac9794` at `03ae66a`):

- **R46-B1** — the `e` route splits file/anti tails on `\`
  (`src/cli.rs:1319`, `safe_output_path`'s
  `stored.rsplit(['/', '\\'])`; `k2_file_tail_guard` and
  `is_dot_only_member` only know `/`): on `e` and `e -f`, ours maps
  `x\.`, `x\`, `\.`, `.\.`, `\`, `p/x\.` all onto `OUT/_` and `a\q` onto
  `OUT/q` — it overwrites/empties live files at rc 0 where 7zz (both
  builds, ± `-y`) treats `\` as an ordinary name character and lands the
  literal name; and the BACKSLASH anti entries DELETE the live files
  (`A_bs` `x\.` anti → `- x\. -> OUT/_ (removed)`, `A_aq` `a\q` →
  `q` deleted) where theirs keeps; E_bs (all-empty no-streams, `x\.`)
  empties `_=OLD` to 0 bytes. Cell group including a real `7zz a` of two
  Linux files (`notes\.`, `dir\report`): ours rewrote them at rc 0.
  Present since #206 (round 28); round 29 measured only the x route and
  called it no-loss.

The standing loop opens **round-46 item 1 = the backslash-tail parity**:
the `e`/`-f`/anti realized faces map and act on the literal name only
(the `/` separator law), row-for-row with both builds; the party queue
is the r46_* fixture set committed raw, the gate row the lanes commit,
and the exact one-commit PR ritual.

Everything else survived: the sonnet's own battery rows are green, and
its attack field ran out besides this class (the round-44 classes stayed
closed).

