## Verdict: BROKEN (4 classes)

I re-ran the claimed rows on both 7zz builds (23.01 at `/usr/local/bin/7zz`, 25.01 at `vendor/bin/7zz`) and against our binary at da4f01b (`target/release/7zippy`, sha256 `8a47e8cb9528ce91ddf6f5cd04bfc3f6082ab447731d8ed109fdb42e3601461e`; a rebuild gave the same sha). The claimed rows all match. The boundary hunt found four classes where ours exits rc 0 but both 7zz builds stop, and two of them write or destroy bytes. I changed nothing in the repo; all scratch is in `/tmp/rb31x` (`bin/k.sh`, `p.sh`, `a.sh`, `mk.py`).

### Standing rows: green
- **My probe:** `7zippy-disproof/scripts/fleet/zfleet probe --rows all`, built at 60b4953 (da4f01b plus a study-only commit).
  - Receipt: `/tmp/fleet-tools/DL/zfleet-DL-60b4953-1797792824.jsonl`, digest `97e902017e02266e`, binary_sha256 `8a47e8cb9528ce91`.
  - pristine130, exh_lzma (288), exh_lzma2 (256), exh_delta (256), patch512, comp16 (645 cases), props300, fork (144) are all 0.
  - a4_compound is `[23, 3, 3, 1760]`, so 1760 holds.
- **Binary identity:** the row scripts hardcode `/home/termag/termag/projects/7zippy-p19/target/release/7zippy`. Its sha256 is `8a47e8cb…`, the same binary as above.
- **Close receipt:** `zfleet-DL-da4f01b-1797792500` (digest `da6b6a67b3c505bf`, all 9 rows ok) exists only in the 7zippy-disproof working copy and `/tmp/fleet-tools/DL`. It is not in p19's `docs/board/fleet-receipts/`.

### What survived
- **K1-R claimed grid (38 names), all matching row-for-row:**
  - a.001, a.0001, a.00001, a.000001, a.001.001 → `a~`
  - v.01 / w.00 → `v~` / `w~`
  - c.zip.001 → `c`; a.7z.001 → `a`
  - a.02, a.10, a.0, a.1, a.0002, a.010, a.z00, a.z1 → `a`
  - a.7z.002, c.zip.002, a.7z.0, `a b.002`, a.002, b.7z.002 land under the plain ext law (`a.7z`, `c.zip`, `a b`, …)
  - .001 / .01 / .0001 / .0000 → two tildes; .002 → one tilde
  - s.00001 → `s~` + `s`; s.7z.0 → `s.7z` + `s`
  - Expected convention-only rows: s.002, s.1, s.z1 (7zz rc 255, ours rc 1, no OUT) and .z01/.Z01/.zip.z01/.7z.z01/.z100 (7zz rc 2, ours rc 1, no OUT on x/e/l/t).
- **K1-R boundary names (40) match too.** These include z.001.001 → `z~`, a.001.002 → `a.001`, a.002.001, a.01.01, a 30-digit `…001`, the u64-wrap values a.18446744073709551617 and a.4294967297 → `a`, Arabic-Indic digits, a.z000/a.Z00/a.z0, `a..001`, `a.001.`, `a~.001` → `a~~`, and a.z01.7z.
- **Alias vs real member collisions:** with a member named `a`, the peeled faces a.001/a.00001/a.01/a.00 land `a~` + `a` on all three. The numeric-strip collisions refuse per the K2 convention.
- **M1 round-30 recipe (`/tmp/rb30/bin/m1run.sh`):** all 12 faces give ours rc 1 and all 36 outside targets stay `TGT`.
- **M1-P file faces:** escape, new-target escape (`d/e/f`), mid-chain links (`d/e → V`, and `d → sub` with `sub/e → V`), the solid fixture, and the e face all refuse. The inside link, the leave-and-re-enter link (`../OUT/sub`), an absolute inside link, and a chain via an outside hop that comes back in all land rc 0, matching 7zz. Dangling gives 7zz rc 2 and ours rc 1.
- **M1-A:** symlink to a non-archive, dangling link (errno 17), plain non-archive, empty file, directory in the way, and the `-y` variant all refuse with the victim intact. A fresh path gets rc 0.

### Class 1 (K1-R): a `.zNN` split name under a peeled first-volume index lands
`k.sh` on `r28_k3_ms.7z`, CMD x, e, l and t each:

| name | 7zz 23.01 / 25.01 | ours |
|---|---|---|
| a.z01.001 | rc 2, no OUT (`ERROR: a.z01.001`) | **rc 0**, lands `a=zero, s=named` |
| a.z01.01, a.z01.00001, a.z01.000, a.z02.001, a.Z01.001, a.z100.001, a.z01.001.001 | rc 2, no OUT | **rc 0**, lands `a` + `s` |
| a.zip.z01.001 / a.7z.z01.001 / .z01.001 | rc 2, no OUT | **rc 0**, lands `a.zip` / `a.7z` / `.z01~` |
| l / t on all of the above | rc 2 | **rc 0** |
| `-f0` on a.z01.001 | n/a | **rc 0**, lands `OUT/a` |

7zz peels the first-volume index and then applies the split-open rule to what remains. Ours does the split check only on the raw name. Non-index tails (a.z01.002, a.z01.1) land `a.z01` on all three, as they should. I re-ran this outside the harness: 7zz rc 2 with an empty OUT, ours rc 0 with `OUT=a s`.

### Class 2 (K1-R): two zero-name members colliding through a numeric strip overwrite at rc 0
The fixture `m2.7z` has two empty-name members, `zero` and `named` (built with `mk.py`).

| name | 7zz both builds | ours |
|---|---|---|
| m2.002 | rc 255 (replace prompt), `m2=zero` | **rc 0**, `m2=named` |
| m2.001 / bare m2 | rc 255, `m2~=zero` | **rc 0**, `m2~=named` |

The guard at `src/cli.rs:1425-1431` skips members with empty names, so a zero-vs-zero collision is never checked.

The "ext-derived rc-0 overwrite (mn.7z/m2.7z twins)" claim does not hold without `-y`:
- `7zz x mn.7z -oOUT </dev/null` prints `Would you like to replace the existing file: OUT/mn … Break signaled`, rc 255, `mn=zero`.
- The committed `r28_k3_m2.7z` gives 7zz rc 255 with `m2=one`, while ours gives rc 0 with `m2=two, real=R`.
- s.7z/.zip/.tar/.foo with a member `s`, and a.7z/a.zip with a member `a`, all give 7zz rc 255 and ours rc 0.
- Only with `-y` does 7zz give the documented rc-0 `mn=X` face.

So the comment at `src/cli.rs:3431` ("7zz 23.01/25.01 row-for-row") is wrong for the no-`-y` face. Under the K2 convention these are the same class as s.002 and should refuse.

### Class 3 (M1-P): directory creation writes through an escaping parent link at rc 0
`p.sh` with `OUT/d → $V`, where `$V` is outside out_dir:

| archive | 7zz both builds | ours |
|---|---|---|
| `d/nd` (empty dir) | rc 0, creates `V/nd` | **rc 0, creates `V/nd`** and V's mtime moves |
| `d/nd/nd2` | rc 0, creates `V/nd/nd2` | **rc 0, creates `V/nd/nd2`** |
| `d/nd` + file `zz`, nd mode 700 | rc 0, `V/nd` mode 700 | **rc 0, `V/nd`** (mode 775) |
| mid-chain: `mkdir d; ln -s $V d/nd`, member `d/nd/nd2` | rc 0, `V/nd2` | **rc 0, `V/nd2`** |
| dir entry `d` only | rc 2 `Cannot create folder : errno=17` | rc 0 (nothing written, but the rc diverges) |
| `-f0` on `d/nd` | n/a | rc 1 refuses |

This writes outside OUT at rc 0 with no `-y`, which the claim's own rule ranks as BROKEN. The full-extract directory path is unguarded even though `-f` is guarded. I re-ran it outside the harness and got rc 0 with `outside v: nd` for all three binaries.

### Class 4 (M1-A): a file that only carries the signature is truncated at rc 0
`a.sh`, running `a out.7z in.txt` with this file already at `out.7z`:

| file in the way | 7zz both builds | ours |
|---|---|---|
| 6-byte bare signature | rc 2 `Cannot open the file as [7z] archive`, intact | **rc 0, replaced** (99 bytes) |
| first 32 bytes of a 7z | rc 2, intact | **rc 0, replaced** |
| first 100 bytes of a 7z | rc 2, intact | **rc 0, `bytes_intact=NO`**, size 86 |

`has_7z_signature` (`src/cli.rs:1311`) checks only the first 6 bytes, so any file starting with the signature passes as a valid archive.

### Boundary notes (no hard break)
- **Symlink to a valid 7z** (outside: `ln -s $V/vic.7z out.7z`; inside: `ln -s real.7z out.7z`): 7zz gives rc 0. It replaces the link with a regular file holding both members and leaves the target untouched. Ours refuses rc 1 and loses nothing. So the claim "a symlink → 7zz rc 2" holds only when the link points at a non-archive.
- **"Valid 7z keeps the rebuild face":** 7zz `a` onto an existing archive gives `{hostname, in.txt}`; ours gives `{in.txt}` only. The existing member is dropped at rc 0. This is a standing convention rather than a round-31 regression, but it loses bytes compared with the oracle.

### Self-disproof
- I re-ran Classes 1–4 from scratch with plain commands outside the harness. All four reproduced.
- My first standalone D1 rerun printed rc 0 for 7zz. That was my own scripting bug: a `$(…)` in the echo reset `$?`. Re-run correctly, it gives 7zz rc 2 with no OUT and ours rc 0 with `a s`.
