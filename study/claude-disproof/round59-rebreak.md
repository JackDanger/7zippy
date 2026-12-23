<!-- Banked verbatim from /tmp/rb60/round59-rebreak.md (the re-break run at
     82b55b3 on merged 7ef2938; the sonnet's own probe 9/9 digest
     330a9a747cd45310; 340-shape grids + 13,560 + 5,976 + 6,000-face sweeps
     with the pre-58/57 disproves). TWO classes bank for round-60: -->

# Round-59 re-break — BROKEN (R60-B1, R60-B2)

HEAD 82b55b3 (src == 7ef2938), ours sha256 c893af921b20df9b…; 7zz 23.01 60fc00b4…, 25.01 e5ab3818…. No -y, stdin EOF.
Harness: /tmp/rb60tools/{cmp,par,fpar,classify}.py; crafts /tmp/rb60/{walk,rp,rp2,rnd3,pin,real}.

## R60-B1 — ABS-join (sym0/junction) drops the trailing separator (and 23's kept empty segments)
Ours `<OUT>/tgt`; 23.01 AND 25.01 `<OUT>/tgt/`. 23.01 removes `.` and pops `..` but keeps empties (`a//` → `<OUT>/a//`); 25.01 collapses
doubles but keeps the trailing `/`. Ours (Path::components) strips both → matches neither. x, e and -f identical.
Regression: r57 (0430f04) keeps `<OUT>/tgt/`; r58 (29f6707, the #289 lexical join) and HEAD strip it.
Pins: r60_b1_top_jn_trail d8312844…, r60_b1_top_sym0_trail 8b0a6a2d…, r60_b1_n1_jn_trail b48c52b9…,
r60_b1_top_jn_dirtrail 6db64ce6…, r60_b1_top_sym0_dottrail 090c5fb9…, r60_b1_top_jn_dbl fa3dfdc5… (z23 `<OUT>//tgt`, z25 refuses).

## R60-B2 — unix-typed link with a LEADING BACKSLASH target is refused; both builds land it raw
`s -> \tgt`, `\`, `\..\..\etc`, `\\srv\share`: both builds rc 0, link lands verbatim; ours "Dangerous link path was ignored", rc 1.
Real archive: `7zz a -snl` of Linux symlinks (realbs.7z 201f7ce5…). Pre-existing since r54 (9d97184 `starts_with(b"\\")`), never banked.
WSL with the same text: z23 converts `\`→`/` and refuses (ours = z23, correct) — the gate must be per-type.
Pins: r60_b2_top_unix_bstgt b697fe4c…, r60_b2_top_unix_bs 8887885f…, r60_b2_n1_unix_bsup 45fcfc53…, r60_b2_top_unix_unc 2b6900cc….

## Faces
| Road | Faces | OURS-DIFF-BOTH |
|---|---|---|
| 1 walk, unix -snl, 340 targets × depth 0-3 × x/e | 2712 | 0 |
| 1 walk, sym1(\ and /)/sym0/jn/WSL, same grid | 13560 | 368, all R60-B1 (23 targets × 4 depths × 2 types × x/e) |
| 1 \??\, C:\, UNC, \??\UNC prefixes + unix/WSL backslash | 5976 | 224 R60-B1 (drive-letter rootless), 80 R60-B2 |
| 1/5 random multi-link chains, mixed types, NUL cuts (3000 arcs) | 6000 | 692, all R60-B1 |
| 2 -f route vs 7zz `x arc name` (walk + rp sweeps) | 2712 + 13560 | 0 + 368 (the same set as x/e) |
| 3+4 every prior craft under /tmp/rb54 (1818 arcs), HEAD vs r58 | 3636 | 130 movers, all now == z23; 206 unchanged since r58, all banked (171 prompt/pre-fire, 24 unsafe member name, 10 ENAMETOOLONG, 1 e-sibling) |
| 4 battery `cargo test --workspace --release` | 413/0/2 | — |
| probe zfleet --rows all | 9/9 [0], a4 [23,3,3,1760] | receipt /tmp/fleet-tools/DL/zfleet-DL-82b55b3-1798012553.jsonl digest 330a9a747cd45310, binary_sha256 c893af921b20df9b == banked 7ef2938 |

Not counted: write-through-under-dangling-link (banked r31 M1-P abort), e-route name collisions (banked prompt law).
The r59 claim itself (the walk) survives every face; the breaks are the join text (B1, r58 regression) and the unix lead-backslash gate (B2).

## Disproof rows
| Claim | Attack | Result |
|---|---|---|
| B1 is real, not a harness artifact | manual x + readlink, three bins | survived: ours `/…/OUT/tgt`, both `/…/OUT/tgt/` |
| B2 is real | manual x + readlink | survived: ours rc 1 NONE, both rc 0 `\tgt` |
| B1 is a regression | r57 / r58 builds on the pins | survived: r57 keeps `/`, r58 strips |
| probe identity | binary_sha256 vs the banked receipt | survived: c893af921b20df9b both |
