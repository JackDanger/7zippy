# Round-44 re-break report (HEAD e983355, #253)

**Verdict: BROKEN.** Two classes (B1, B2). In both, a live `_` file is silently overwritten or truncated at rc 0. Both builds of 7zz keep it, and on the same archive without the trigger ours refuses rc 1. Each class has one cell that #253 itself made worse: it refused before the fix and overwrites after.

Everything else in the round-44 claims held, along with the standing rows and the earlier round faces I re-ran.

**Setup.** I tested the on-disk HEAD binary, sha256 `e81698c7cc39173a…a93659e`. That matches the close receipt `zfleet-DL-55761df-1797905357` (`binary_sha256: e81698c7cc39173a`, digest `d553f219351659a6`). For "what moved", I built a pre-fix reference from 9ef3d82 (r43, sha `52da2abc…`) under `/tmp/rb44/x/r43`, using `git archive`. I did briefly create a git worktree for that build, then removed and pruned it. The repo is unchanged: `git status` shows only the existing `ddfix/` and `mp/`. Scratch is in `/tmp/rb44` (bin/, c/, nyg1.out, g43.out, g4142.out, oo022.out).

## Breaks

### B1 — `-f IDX` skips the K2 file-tail guard (P1/P3 faces)
The `-f` route still gates on the old predicate at `src/cli.rs:1933`: `(name.is_empty() || is_dot_only_member(&name)) && dest.is_file()`. It never calls `k2_file_tail_guard` (`cli.rs:2659`). So only the bare `.` member is still guarded under `-f`.

Command shape: seed `OUT/_` (or `x/_`, `p/q/_`) = `OLD`, then run `ours $C ARC -oOUT -f 9`. The 7zz comparison selects the same member by name, without `-y`.

| cell | z23 / z25 | ours `-f 9` | ours, no `-f` | r43 `-f 9` |
|---|---|---|---|---|
| r44_F_dsdx (`./.`) x, `_=OLD` | rc255, OLD kept | **rc0, `_`=A** | rc1, OLD kept | rc1, OLD kept ← **#253 regression** |
| r44_F_dsdx e, `_=OLD` | rc255, OLD | **rc0, A** | rc1, OLD | rc0, A |
| r44_F_xdotx (`x/.`) e, `_=OLD` | rc255, OLD | **rc0, A** | rc1, OLD | rc0, A |
| r44_F_xdotx x, `x/_=OLD` (the named extra cell) | rc255, OLD | **rc0, `x/_`=A** | rc1, OLD | rc0, A |
| B_xdd (`x/./.`) e, `_=OLD` / x, `x/_=OLD` | rc255, OLD | **rc0, A** | rc1, OLD | rc0, A |
| B_pqd (`p/q/.`) e, `_=OLD` / x, `p/q/_=OLD` | rc255, OLD | **rc0, A** | rc1, OLD | rc0, A |
| r44_F_dot (`.`) x, `_=OLD` (control) | rc255, OLD | rc1, OLD ✔ | rc1, OLD | rc1, OLD |

I re-derived the first row by hand: ours `-f 9` gives rc=0 with `_` = `A\n`; without `-f` it gives rc=1 with `OLD\n`; 7zz without `-y` gives rc=255 with `OLD\n`.

### B2 — archives with no stream region skip the hoisted guard
`extract_file_targets` returns `Ok(None)` at `cli.rs:2686`, **before** the hoisted K2 loop at `cli.rs:2697`. That return fires whenever `main_streams` is absent, for example when every member is an empty file. The fallback loop at `cli.rs:2085` uses the old `is_dot_only_member` predicate, so every tail name except `.` gets through. The live file is **truncated to 0 bytes** at rc 0.

Fixtures: `/tmp/rb44/c/E_*.7z`, made with `7zz a` from four empty files, then member 0 renamed with ren.py.

| cell | z23 / z25 | ours | r43 |
|---|---|---|---|
| E_dsd (`./.`) x, `_=OLD` | rc255, OLD | **rc0, `_` size 0** | rc1, OLD ← **#253 regression** |
| E_dsd e / E_xsd (`x/.`) e / E_psqsd (`p/q/.`) e / E_xsdsd (`x/./.`) e, `_=OLD` | rc255, OLD | **rc0, size 0** | rc0, size 0 |
| E_xsd x and E_xsdsd x with `x/_=OLD`; E_psqsd x with `p/q/_=OLD` | rc255, OLD | **rc0, size 0** | rc0, size 0 |
| E_d (`.`) x/e (control) | rc255, OLD | rc1, OLD ✔ | rc1 |

I re-derived E_dsd x by hand: ours rc=0 with size 0; 7zz without `-y` rc=255 with `OLD\n`.

## What survived (all checked against both 7zz builds, without `-y`)
- **The named round-44 cells.** r44_F_dot, F_dotx, F_dsdx and F_xdotx on x and e with `_=OLD`: ours rc1 with OLD byte-exact, theirs rc255 on both builds. F_xdotx x with `x/_=OLD`: ours rc1, theirs rc255. P3 clear path: F_dsdx x, n3 (`./.`) and n4 (`././`) land `OUT/_` at rc0, row-for-row with both builds.
- **The anti-collision lane.** A `.` file plus an anti named `_`, an anti-dir `_`, or an anti `x/_` (with an `x/.` file): rc1 with OLD kept on every seeded face (theirs rc255). Clear paths are OK. The refusal fires before anything lands; ours lands nothing where theirs creates the `nn0`/`q` dirs before prompting. That is the standing intent shape.
- **The new tail names on the normal route.** `x/./.`, `x/././.`, `p/q/.`, `x/`, `x//` and `./` with a seeded `_` / `x/_` / `p/q/_` are all CONV (theirs rc255, ours rc1, file byte-exact). Interior forms `./x/./y` and `x/./y/.` route row-for-row.
- **Intra-run doubles.** `./.`+`.`, `.`+`_` and `_`+`.` all refuse with the intra-run law message.
- **Mode.** At umask 022/077/002 the clear-path `_` mode matches both builds (644/600/664). At umask 000 ours gives 666 vs theirs 664, but plain members (`z`, `q/w`) show the same split, so this is the standing file-mode residual, unchanged. It is not `_`-specific.
- **Earlier round faces, compared against the pre-fix r43 build.**

  | grid | cells | moved rows |
  |---|---|---|
  | rb43 c/c2 grid | 936 | 32, all inside round-44 classes: 16 `_=OLD` seeds moving rc0→rc1 with OLD intact, plus the F_dsd/F_dsdx x P3 refuse→land rows |
  | rb41 + rb42 grids | 1152 | 1 (KX2 e: an `x/.` file, P1 by design) |
  | wide `oo` differential (umask 022) | 3486 faces | 15, all F_dsd / F_dsdx / r44_F_dsdx / n3 / n4, i.e. P3 |

- **Standing rows.** My own probe receipt is `/tmp/fleet-tools/DL/zfleet-DL-e983355-1797907173.jsonl`, digest **`962f63e554e1c107`**, `binary_sha256` **`e81698c7cc39173a`** (the on-disk sha). pristine130, exh_lzma, exh_lzma2, exh_delta, patch512, comp16, props300 and fork are all 0; a4_compound is `[23, 3, 3, 1760]`.

## Things that look like breaks but are standing (not counted)
- **A plain member over a live file overwrites at rc 0** (`x`, `./x`, `././x`, `z`). Ours behaves like `-y` for ordinary names; only the synthesized `_` alias refuses. Same as r43.
- **A file over an empty pre-seeded dir.** Ours replaces it at rc0 while 7zz without `-y` gives rc255. Recorded in round28-rebreak.md:77. A non-empty dir is never deleted (ours rc1).
- **Keep-going.** Their rc2 vs our rc1, for example on the `x=OLD` seed with an `x/.` member.
- **Names containing `..`.** The x-route unsafe-path refusal is recorded (round43 P4). The e route `x/..` fails rc1 with the misleading text "Cannot delete output folder : Directory not empty", where 7zz lands `_` at rc0. strace shows no unlink or rmdir, so nothing is deleted. Same as r43; pre-existing wording/rc residual.

## Self-disproof
| claim | attack | result |
|---|---|---|
| B1 is real and new on F_dsdx x | hand-run ours `-f 9` / no `-f` / 7zz without and with `-y` | survived: rc0 `A` vs rc1 `OLD` vs rc255 `OLD`; r43 rc1 |
| B2 is real | hand-run E_dsd x and E_xsd e | survived: ours rc0, 0-byte `_`; 7zz rc255, `OLD\n` |
| the binary is HEAD | `cargo build --release` was a no-op on sha; receipt sha matches | survived |
| B1/B2 aren't the standing plain-name `-y` convention | same archives without the trigger refuse rc1 on ours; the `.` control refuses on both routes | survived: these are gaps in the `_` guard, not the overwrite convention |

**Classes:** **B1** (`-f IDX` uses `is_dot_only_member` at `cli.rs:1933`, not `k2_file_tail_guard`) and **B2** (the `Ok(None)` early return at `cli.rs:2686` sits above the hoisted guard, and the fallback loop at `cli.rs:2085` uses the old predicate).
