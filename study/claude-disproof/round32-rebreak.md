# Round-32 re-break report

**Verdict: BROKEN, in four classes.** The worst one (B1) is a regression introduced by #222: on the streamed extract route, ours changes the permissions of a directory outside OUT and still exits rc 0.

## Identity and standing rows
- **Close receipt:** `zfleet-DL-8e7a87c-1797807550` (digest `8287efa099238ce2`). It exists only in the 7zippy-disproof copy and `/tmp/fleet-tools/DL`, not in p19's `docs/board/fleet-receipts/`. Its `binary_sha256` `e53c8995cbd546c0` matches the p19 on-disk binary (`sha256sum target/release/7zippy` gives `e53c8995cbd546c0…`).
- **My own probe:** `zfleet-DL-6121329-1797808218.jsonl`, digest `333d927e039de88c`, `binary_sha256` `e53c8995cbd546c0` (row_bins point at the p19 binary). Results: pristine130, exh×3, patch512, comp16, props300 and fork all ok with count 0; a4 is `[23, 3, 3, 1760]`. Load was 0.76 before and 1.41 after.
- **Lock slip:** I took the flock on `bench.lock.fd` instead of `bench.lock` itself. I wrote the stamp `HOLDER=rb32-rebreak` into `bench.lock`. Nothing else was holding the lock.
- **Baseline build:** for regression attribution I built the round-31 close (37f6cd6) into `/tmp/rb32x/w/tgt`.

## B1 — M1-P-2, regression from #222: the streamed route chmods outside dirs at rc 0
The archive is `/tmp/rb32x/dm/dstream777.7z`: a dir `d` with mode 777 plus a file `x` with data. Before the run, `OUT/d` is a symlink to an outside dir `V`. Reproduced by hand:

```
before V=755
ours x … -oOUT  → "+ d -> OUT/d/ (dir)", rc=0, after V=777
7zz -y          → rc=2, V=755
```

| face | 7zz 23 / 25 | ours 8e7a87c | ours 37f6cd6 |
|---|---|---|---|
| `d` 777 + `x`, OUT/d → V | rc 2 `Cannot create folder : errno=17`, V 755 | **rc 0, V chmod 777** | rc 0, V 755 |
| `d` 700 + `x`, OUT/d → V | rc 2, V 755 | **rc 0, V 700** | — |
| `d`, `d/e`, `d/nd` (777) + `x`, OUT/d → V | rc 2, V/e and V/nd 755 | **rc 0, V/e and V/nd 777** | rc 0, 755 |
| inside link (OUT/d → real) | rc 2 | rc 0 | rc 0 |

- **Cause:** the symlink refusal lives only in `apply_dir_entry`, which only the no-stream route calls (`src/cli.rs:1538`).
- The streamed collect pass at `src/cli.rs:1623-1631` runs `create_dir_all` and then `apply_dir_entry_mode`. `set_permissions` follows the link.
- So the claim that a dir entry onto a symlink refuses in both directions only holds for dir-only archives, like the 74-byte `r32d_dentry.7z` fixture.

## B2 — M1-P-2, regression from #222: the dir-mode law doesn't match 7zz
- **7zz's law, measured:** both builds land `(mode | 0700) & 0777 & ~umask`, on new dirs and on existing ones (OUT/sub with header 777 gives 755).
- **Ours** lands the header's `mode & 07777` exactly, with no umask, no owner-rwx floor, setuid/setgid/sticky kept, and mode 0 skipped. This is `/tmp/rb32x/bin/dm.sh`:

| archive | umask | 7zz (both) | ours | ours r31 |
|---|---|---|---|---|
| nested `a/b/c`=750 | 077 | 700/700/700 | **755/755/750** | 700/700/700 |
| `r32d_dirs.7z` (the committed fixture) | 077 | nd2=700 | **nd2=750** | 700 |
| m777 | 002 / 022 / 077 | 775 / 755 / 700 | **777 / 777 / 777** | 775 / – / 700 |
| sticky 1777, setgid 2750 | 002 | 775, 750 | **1777, 2750** | 775 |
| ro500 | any | 700 | **500** | 775 |
| m000 | 002 | 700 | **775** | — |
| `ro500empty` (dir 500 + empty `d/e`, no-stream route) | any | rc 0, `d/e` lands | **rc 1, `d/e` never lands** | rc 0, lands |

- Under umask 077 the round-31 build matched 7zz on all six faces I ran; the round-32 build diverges on every one except withdata.
- Ours creates dirs that are readable or writable by other users even when the user's umask forbids it.
- The claim's fixture panel passes only because 700/750 under umask 002/022 give the same bits under either law.

## B3 — M1-A-2, still present inside the claimed class: an archive with trailing data gets destroyed at rc 0
This is `/tmp/rb32x/bin/af.sh`. The archive in the way is `multi.7z` (6 members) with extra bytes appended:

| in the way | 7zz 23 / 25 | ours 8e7a87c | ours r31 |
|---|---|---|---|
| +70 garbage, +1 byte, +1 zero, +512 zeros, a second 7z concatenated | rc 2 `There is some data block after the end of the archive` / `E_NOTIMPL`, **file byte-exact, 6 members** | **rc 0, rebuilt to `{in.txt}` only (99 bytes)** | rc 0, same |

- Ours' `read_archive` accepts the tail, while 7zz's update open refuses it. One trailing byte is enough to lose five other members.
- **Survived** (7zz rc 2 / 255 with the file kept, ours rc 1 kept): sig6, h32, t99 (size 99), t_tail (the end header removed), t_mid, t_last1, bad start-header CRC, bad next-header CRC, `-mhe` without a password. Round-31 ours replaced all of these, so the parse gate works for them.
- **Parses but unsupported coder** (`unkcoder.7z`, method 0x7E): 7zz appends at rc 0, ours rebuilds at rc 0. That's the documented rebuild convention, not a new class.

## B4 — K1-R-2, rule present since round 31 inside the claimed class: no upper value limit on `.zN`
Bisected with 7zz 23 on `l`, both builds agree: `a.z1048577` gets rc 2, `a.z1048578` gets rc 0.

```
OK   a.z1048577        | z23 rc2 | z25 rc2 | ours rc1
DIFF a.z1048578        | z23 rc0 [a=zero,s=named] | z25 rc0 … | ours rc1 REF
DIFF a.z1048578.001 / a.z01048578 / a.z4294967296(.001) / a.z1e20-class → same
```

`split_open_refusal` (`src/cli.rs:1142`) only rejects all-zero values. Ours over-refuses here; nothing is lost, but it is a row-level mismatch.

## What survived (commands in `/tmp/rb32x/bin`)
- **K1-R-2 claimed 13 names** on x/e/l/t: all match (refuse with no OUT; `.002`/`.1` land `a.z01` + `s`). Under `-f 0` the refusals hold.
- **28 deeper crafts all match**, apart from the value-limit rows above. They include `a.z01.000.001`, `a.z01.001.000`, `a.z01.0001.00001.01`, `.z01.001.001`, `..z01.001`, `a..z01.001`, `a.z01..001` (lands), `a.z01.1.001` (lands), `a.z001.001` and Arabic-Indic digits.
- **K1-R grid:** 38 grid names plus 39 boundary names on x and l. The only diffs are the three expected convention rows (s.002/s.1/s.z1), plus `..001`/`..01`: 7zz lands `.~`, ours `_`. That one predates round 32 (r31 does the same).
- **K1-R-3 panels re-measured fresh** (m2/mn/ms × 19 names): refuse vs land matches row for row. The pre-seeded alias (OUT/s=PRE, OUT/m2=PRE) keeps PRE in all three binaries.
  - **Claim wording refuted:** the claim says "ours refuses with zero kept". In fact ours refuses before writing anything, so OUT stays empty (strace shows only `mkdirat OUT`). 7zz keeps the first writer. That matches the commit's convention, and nothing is lost.
- **M1 twelve faces, 36 outside targets:** all `TGT`, ours rc 1 throughout.
- **M1-P file faces** (fonly and solid fixtures; escape, dangling, mid-chain, leave-and-re-enter): match.
- **Round-31 M1-A faces** (symlink, dangling, non-archive, empty file, dir in the way, fresh path): match.
- **Differential, ours 8e7a87c vs ours 37f6cd6:** 1 446 faces, 114 diffs. 48 are the K1-R-3 intra-run class and 66 are dir-mode only, across 11 archives. None fall outside the round-32 classes.

## Boundary notes (no byte loss unless marked)
- **Byte loss, predates round 32, outside these classes:** a named member onto a pre-existing live file overwrites at rc 0. Examples: `x.7z`/`s` with OUT/s=PRE, a plain `p.7z` with f=PRE, and `-f 1`. 7zz stops at rc 255 and keeps PRE. Round 30 already raised this.
- **Predates round 32:** an empty-file member `d` onto `OUT/d → V/e` (a link to an empty outside dir) replaces the user's link with a file at rc 0. 7zz gives rc 255 and keeps the link.
- `-f IDX` skips the intra-run pre-scan, so each single-member run lands its own member at rc 0 (m2=one or m2=two). One write per run, so nothing is lost.
- **After a dir-entry refusal, 7zz keeps going:** it lands `e` and `z`, and writes `V/x` outside through the link. Ours stops at the refusal and lands less.
- **a-face over-refusals:** an SFX-style prefix (7zz appends at rc 0), and `-mhe` with the correct `-p`. In the second case 7zz appends while ours refuses with a message saying "7zz rc 2", which is wrong for that face.
- **File modes predate round 32:** at umask 002 ours lands 664 where 7zz lands the header's 644.

My scratch files are only under `/tmp/rb32x`. I changed nothing in the repo; the only other writes were the lock and stamp files under `/tmp/jz-fleet`, the probe's receipt in `/tmp/fleet-tools/DL`, and the probe's up-to-date `cargo build --release` in the disproof lane.
