# Round-34 re-break report

**Verdict: BROKEN, in one regression class (C1), plus one claim-scope refutation (C2) that is not a regression.**

- **C1:** the new M1-P-4 pre-pass chmods directories **outside `-oOUT`** through an escaping parent symlink, *before* ours' own escape refusal fires. ae9602c didn't do this. It is a moved row outside the C2-unsearchable class, so it breaks the "differs on C2 faces and nothing else" differential claim.
- **C2:** with a child-before-parent dir order, the pre-existing-000 face still loses the whole landing, including a member 7zz lands. The old build does the same.

M1-A-4 survived every hunt, and so did the memory bound, the regression grids and the standing rows. I changed nothing in the repo. Scratch is in `/tmp/rb34`:
- `bin/c7.py`: a minimal 7z writer that keeps entries in the order given.
- Harnesses: `bin/dm4.sh`, `pv.sh`, `lnk.sh`, `af5.sh`, `zh.py`, `oo.sh`.
- Builds: `tae/` is ae9602c and `t6/` is 6e42c91, both made out of tree with `git archive`.

## Identity and standing rows
- **Close receipt:** `zfleet-DL-6e42c91-1797824607`, digest `b1484801c2ce431f`. It lives only in 7zippy-disproof and `/tmp/fleet-tools/DL`, not in p19's `docs/board/fleet-receipts/`.
  - Its `binary_sha256 14a12b2a12685a81` matches `sha256sum target/release/7zippy` in p19 (`14a12b2a…`). a4 is 1760.
- **My probe:** `zfleet-DL-8ad4cfd-1797825628.jsonl`, digest `2dd544e0c3984428`.
  - `binary_sha256` and row_bins (the p19 binary) are both `14a12b2a12685a81`.
  - pristine130, exh ×3, patch512, comp16, props300 and fork are all ok with count 0. a4 is `[23,3,3,1760]`.
  - Load was 1.58 before and 1.60 after.
  - Lock stamp: `HOLDER=rb34-rebreak PID=1918789 START=1797825583`. The previous stamp (`rb33-rebreak PID 1124205`) belonged to a dead process.
- **Successor commits:** 8ad4cfd versus 6e42c91 has an empty diff on `src/`.

## C1: M1-P-4. The pre-pass chmods an outside dir through an escaping parent link, then refuses
**Cause:**
- `src/cli.rs:1673-1681` runs `symlink_metadata(dest).is_dir()`, then `apply_dir_entry_mode`.
- `symlink_metadata` only refuses a symlink in the *final* component. `OUT/L/sub` resolves through `OUT/L → VIC`.
- The escape check `refuse_traversing_parent_links` (`cli.rs:1875`, inside `extract_file_targets`) runs **after** the pre-pass.

The fixture is `lsub.7z`, a stock 7zz archive with entries `L`, `L/sub` (mode 777) and `L/sub/f`. `OUT/L` is a symlink to `VIC`, and `VIC/sub` already exists at mode 700.

```
umask 000:  z23/z25 rc2 VIC/sub=777 (f written)   old(ae9602c) rc1 VIC/sub=700   ours rc1 VIC/sub=777
umask 022:  z23/z25 rc2 VIC/sub=755               old rc1 VIC/sub=700            ours rc1 VIC/sub=755
ours wording: "Cannot write OUT/L/sub/f : a parent directory symlink escapes out_dir … ours refuses non-interactively"
strace (ours): fchmodat(AT_FDCWD, "OUT/L/sub", 0777) = 0   → then rc=1
clean HEAD build t6: rc=1, VIC/sub 777 (same)
```

The `pv.sh` panel (pre-existing `V/e` at 700, umask 000, with the link both as `out` and as a `chain`) shows which rows moved:

| archive | 7zz 23/25 | old | ours |
|---|---|---|---|
| `de777y` (`d/e` + `d/e/y`) | rc 0, V/e=777, y written | rc 1, **V/e=700** | rc 1, **V/e=777** |
| `dde777y` (`d`, `d/e`, `d/e/y`) | rc 2, 777 | rc 1, 700 | rc 1, **777** |
| `de777dot` (`d/e` + `../evil`) | rc 0, 777 | rc 1, 700 | rc 1, **777** |
| `de777` (dir only) and `de777x` | rc 0, 777 | rc 0, 777 | rc 0, 777 (pre-existing; matches 7zz) |

**Ranking:**
- 7zz itself follows the link, so this is not an oracle divergence.
- It is a regression versus ae9602c on non-C2 faces (`VIC/sub` is searchable).
- Ours' refusal faces now carry an outside side effect: a dir outside OUT becomes world-writable while ours reports that it refused the escape.
- It also extends the round-33 boundary note: "a pre-existing outside V/e is never touched" was already false for dir-only archives, and is now false on the refusal faces too.

## C2: M1-P-4 "the failures are gone" is refuted for child-before-parent order (bytes lost; not a regression)
`rev.7z` has the order `a/b/c, a/b, a, d, e, files`, with `OUT/a` and `OUT/a/b` pre-existing at 000.
- The pre-pass `symlink_metadata(OUT/a/b)` hits EACCES and skips. It then chmods `a`.
- `extract_file_targets`' `create_dir_all(OUT/a/b/c)` gets EACCES, and the run aborts.

```
rev PRE=[a:000 a/b:000 …]: z23/z25 rc2 a:755 a/b:0 e/f=FFFF   old rc1 (nothing)   ours rc1 a:755 a/b:0 e/f=-
```

The unrelated `e/f`, which both 7zz builds land, is lost. The same all-or-nothing loss also shows up with a **stock** 7zz archive that has no dir entries (`7zz a fonly.7z a/b/c/g e/f`, `OUT/a` at 000): 7zz lands `e/f` at rc 2, while old and ours land nothing at rc 1.
- The root is the recorded "7zz keeps going after a refusal" boundary, so I rank this as low severity and pre-existing.
- It is still a bytes-lost row inside the claim's own entry-order hunt.
- The wording is honest: `IO error: Permission denied (os error 13)`.

## What survived (command → result)
- **M1-P-4 claimed faces** (`dm4.sh`, 4 builds):
  - m755 with `OUT/e` at 000, m755 with `OUT/a` at 000, and m000 with everything at 000: ours rc 0 with every mode and member matching both 7zz builds. Old is rc 1.
  - The same holds on my `std.7z` craft.
- **PRE=0500 with a 744 header, and the wider matrix:** 5 header modes (744/500/000/555/777) × PRE 500/555/444/100/000 × umask 022/077/000 → **75/75 OK**.
- **Files-first order** (`ffirst` and `frev`): 7zz walks in entry order and fails members (rc 2). Ours' pre-pass lands *more* (rc 0). That's a boundary note with no bytes lost.
- **`-f IDX` against a 000 ancestor:** ours `-f 5`/`-f 6` refuse rc 1 (`cannot create OUT/a/b/c` / `cannot write OUT/e/f: Permission denied`). 7zz's filtered `x … a/b/c/g` also refuses with `errno=13`, and leaves `OUT/e` at 0. Parity: neither filtered run applies the dir law.
- **Flat `e` mode with a pre-existing `OUT/e`/`OUT/a`** at 700/000/500: 4/4 builds identical (rc 0, 755).
- **EPERM face**, which #229 said wasn't measurable: `x -o /usr` with dir entry `share` (root-owned). 7zz gives rc 2 `Cannot set file attribute : errno=1`. Ours gives rc 1 `cannot chmod /usr/share: Operation not permitted (os error 1)`. That's an honest IO wording, never "invalid header", and nothing landed.
  - Immutable dirs and mount points couldn't be measured: no sudo, and `unshare -rm` gives `uid_map: Operation not permitted`.
- **Stream-less route** (no pre-pass): old and ours are identical. The `ns_rev` loss is the same keeps-going boundary.
- **M1-A-4 hunt** (`af5.sh` on a/l/x/t × 4 builds):
  - These all refuse on every face with the file byte-exact, matching 7zz rc 2: `len_exact`, `len_m1`, `eof_minus32`, `off32_64B`, `off32_sig` (an offset of exactly 32), `off_to_valid` (nhs 0 pointing at a valid second archive), `only32_off1`, `only32_offhuge`, `only32_off2e64m1`, and a bad start CRC.
  - The offset-0 control (`only32_off0`) keeps the rebuild at rc 0.
  - Offset 0 with trailing text or a valid archive behind it: the a-face refuses. The read side is rc 0 everywhere, but ours doesn't print 7zz's "There are data after" warning (a wording note).
- **Round-33 trailing family plus the nhs-0 fixtures** (27 faces): every claimed face holds. zhdr_crc stays split as 23 rc 0 / 25 rc 2 / ours rc 1.
- **Memory** (`/usr/bin/time -v`, a-face plus l/t):

  | face | 7zz 25 maxrss | ours maxrss |
  |---|---|---|
  | big5g | 5248 KiB | 2688 KiB |
  | bad start CRC + 5 GiB | 4992 KiB | 2432 KiB |
  | sig-only + 5 GiB | 5120 KiB | 2304 KiB |
  | nhs-0 + 5 GiB | 5120 KiB | 2432 KiB |

  Every file kept its size. Ours stays O(header span).
- **Regression grids:**
  - K1-R g77/g28 on x and l, plus k3 m2/mn/ms × 19 names: **269/269 rows identical** to round-33's `kgrid.out` (order-insensitive diff).
  - K1-R-4 cap band, 32 names × x/l: **64/64 OK**.
  - M1 faces, real_lnk plus empty_lnk × 6 faces × ±`-y`: 24/24 with ours at rc 1, and **72/72 `tfile=TGT`**.
  - Round-33 mode matrix (`dmx.sh`, 25 archives × 5 umasks × 3 PRE): **375/375 OK**.
- **Differential, ae9602c versus round-34** (`oo.sh`, 2208 faces × umask 022/077): 84 diffs per umask. **All 84 are nhs-0 faces**, old rc 0 versus new rc 1 with an identical tree. The oo seeds have no 000 or escaping-link seeds, which is why C1 is invisible there.

## Lane notes (no bytes)
- **Many dirs** (5000 dirs, 5 runs each, contested load around 3, so relative only):
  - Fresh extract: ours is about equal to old (~800 ms; 7zz 25 ~330 ms).
  - Re-extract over an existing tree: ours ~870 ms versus old ~645 ms.
  - strace: `extract_umask()` (`cli.rs:1462`) runs once per dir in **both** passes. That makes 20 000 `7zippy-umask-probe` mkdirat/rmdir pairs in /tmp, versus 10 000 before.
  - The doubled fchmodat (10 000) matches 7zz's own count.

## Disproof of my own rows
| claim | attack | result |
|---|---|---|
| C1 is real | strace shows `fchmodat("OUT/L/sub",0777)=0` before rc 1, and it reproduces on the clean out-of-tree HEAD build t6 | survived |
| C1 is new in round 34 | the ae9602c build leaves `VIC/sub=700` on the same face, and the pre-pass is only in the #229 diff | survived |
| C2 is not a regression | old (ae9602c) also loses everything on rev and fonly | survived (ranked as pre-existing) |
| binary identity | probe `binary_sha256` matches the p19 on-disk binary | survived |
