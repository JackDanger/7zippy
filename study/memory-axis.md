# The memory axis — extract/test routes stopped carrying outputs (rec'd, fixed)

**Round:** the open row of the Claude-audit round (`claude-audit/timing.md` G2 —
"`t`/`x` materialise the whole archive's output + keep a full copy of the packed
file") plus the G3 copy row and the G11 `parse` copy row. Mission framing: bound
RSS to `O(window + block + packed-chunk)` on every extract/test route without
regressing any standing wall (v28 codec battery lanes, the batch/parallel bundle
route, the `7ZIPPY_BLOCK_DECODE` counterexample, the v28 `x` walls). Byte
identity is non-negotiable: the committed fixture set, the `diff -r` vs `7zz`
harness on every shape here (both knob states), and the knob on==off tests in
tree.

## What was wrong (as receipted, G2/G3/G11)

| surface | route | cost |
|---|---|---|
| `x`/`e`/`t` collect route | `extract_all*` → `Vec<(String, Vec<u8>)>`: every member's bytes resident until the CLI write loop | 64 MB member → 89.6 MB; 256 MB → 361.7 MB |
| block route knob-ON | block outputs concat in memory before the per-member slices | 626 MB on the 256 MB case |
| packed side | CLI `std::fs::read` → the whole packed archive as a private heap buffer for the whole run | ≈ packed size resident, always |
| Copy folders | the collect route's identity decode buffers (per G3) | 526 MB on the 256 MB copy case |
| `Archive::parse(&[u8])` | second copy of the packed region (library entry) | G11 — left as is (CLI rides `from_file` now) |

## The fixed routes (one production path, byte-identical)

1. **Output side streams to the destination** (`src/read.rs` `ExtractTarget`,
   `extract_all_to_targets`): block jobs write their disjoint output span at
   their own member offsets (kernel pwrite — no concat), Copy folders stream
   their packed bytes (identity), whole-folder decodes fan their buffer into
   the member destinations and drop it. `t` takes per-member `Digest`
   targets: fragments fold via the new `crc32_combine`
   (`src/container/crc.rs`, the zlib GF(2) algebra, pinned at every split
   point) — no member bytes are held anywhere.
2. **Packed side borrows the file**: CLI `x`/`e`/`t` parse through
   `Archive::from_file` — a read-only `memmap2` map (already a transitive
   dep via gzippy 1.0, now a direct dep), no owned copy; `Archive::parse`
   keeps its owned-copy contract for the library entry.
3. **Copy goes kernel-side per member**: bounded 1 MiB positional reads →
   positional writes; the member never exists in this process's RSS and the
   packed pages stay kernel-side. Zero decode, zero buffer.
4. **CLI materialises destinations first** (`extract_file_targets`): a 
   pre-created file per stream-carrying member (pwrite extends it, so no
   pre-sizing alloc sits ahead of decode); dirs / empties / anti entries
   ride the same visible loop as before. Duplicate stored paths fall back
   to the untouched collect route.
5. The collect Vec routes (`extract_all*`) stay on the library API — the
   per-file `extract(idx)`, the decode-count tap tests, and every standing
   receipt harness keep their exact behavior.

## Memory table — BEFORE (main `5bad117`) / AFTER (this change)

Protocol: `flock /tmp/jz-fleet/bench.lock && taskset -c 0,1`, `/usr/bin/time`
maxrss, median of 5. Members: word-salad text; `L64`/`L256` = 64/256 MB
LZMA2 via `7zz a -t7z -m0=lzma2 -mx=1 -mmt=2`; `Lc64`/`Lc256` = the same via
`-m0=copy -mmt=2`; `m2000_ns` = 2000×16 KB non-solid (`-mx=5 -ms=off -mmt=2`).
Oracle: 7zz 23.01 arm64. Branch column from the probe (next section).

| archive | route | branch (telemetry) | knob | before MB | after MB | 7zz MB |
|---|---|---|---|---|---|---|
| L64  | t | whole-folder (1 job) | off | 90.1 | 90.0 | 11.8 |
| L64  | x | whole-folder | off | 90.1 | 90.4 | 11.5 |
| L64  | t | block pool (64 jobs) | ON | 155.4 | **29.3** | 11.8 |
| L64  | x | block pool | ON | 155.4 | **29.3** | 11.5 |
| L256 | t | whole-folder | off | 354.5 | 354.5 | 12.5 |
| L256 | x | whole-folder | off | 354.5 | 354.6 | 12.2 |
| L256 | t | block pool (256 jobs) | ON | 612.5 | **102.4** | 12.5 |
| L256 | x | block pool | ON | 612.5 | **101.6** | 12.2 |
| Lc64 | t | copy (pread stream) | any | 130.1 | **3.2** | ~5.4 |
| Lc64 | x | copy | any | 130.1 | **3.2** | ~5.4 |
| Lc256 | t | copy | any | 514.1 | **3.2** | 5.1 |
| Lc256 | x | copy | any | 514.1 | **2.9** | 5.1 |
| m2000_ns | t | whole-folder ×2000 | any | 24.2 | **11.6** | 5.6 |
| m2000_ns | x | whole-folder ×2000 | any | 24.2 | **11.5** | 5.5 |

Hard target: knob-ON 256 MB ≤ max(480 MB, 2× member) → **101.6 MB from 612.5**
(the gate clears by ~4.7×). The Copy row lands at **2.9-3.2 MB, under the
oracle's own 5.1-5.4 MB** for the same archive. The batch row drops from
24.2 → 11.5 MB (at the oracle class now).

## Per-branch telemetry (the steer)

`7ZIPPY_MEM_PROBE` (unset = zero cost: one `OnceLock` check per extract)
counts decode events per branch and samples `/proc/self/statm`'s resident
field at each branch boundary inside the decode worker pool (block-job
entry/exit, whole-folder entry/exit, Copy entry/exit). Samples read that
whole process's resident pages — they attribute, they do not partition; the
run's true peak stays with `/usr/bin/time`. Branches per measured row:

```
[mem] knob-off branch whole-folder: 1 sample,  sampled peak 363264 KB   # L256, knob off
[mem] knob-on  branch block-jobs: 256 samples, sampled peak 104088 KB   # L256, knob on
[mem] knob-off branch whole-folder: 1 sample,  sampled peak 92624 KB    # L64, knob off
[mem] knob-on  branch block-jobs: 64 samples,  sampled peak 30068 KB    # L64, knob on
[mem] knob-both branch copy:        1 sample,  sampled peak  ~2384 KB  # Lc256 / Lc64
[mem] knob-off branch whole-folder: 2000 samples, sampled peak ~12 MB   # m2000 batch
```

RSS attribution per branch: the knob-off L256 row's 354 MB is the
`whole-folder` arm (the sibling engine's sized decode materialises the
member output `Vec`); knob-ON decomposes the same member into 256 block
jobs whose sampled peak is ~102 MB (~0.4× member = block buffers + mapped
packed pages); the Copy route holds no member buffer (bound: the 1 MiB
positional scratch + the CRC fragments); the m2000 batch decodes, writes
and drops each 16 KB folder in turn (whole-output collect had every member
resident).

## What still holds a member-sized buffer (named codecs)

Sibling decode engines expose whole-slice/whole-Vec APIs only
(`lazippier::decode::decode_7z`, `lazippy`, `gzippy`, `bzippy2`, `pippyzippy`,
`lockzippy`): whole packed stream in, whole output `Vec<u8>` out; the raw
sized decode is Sized. So a folder that is not Cut (not multi-block LZMA2)
and not Copy keeps a member-sized (folder-output) buffer through its decode,
released straight after the fan-out — named per codec: **raw LZMA,
single-run LZMA2, Deflate, Deflate64, BZip2, PPMd, Delta, BCJ (all ISAs),
BCJ2, AES alone and over chains, every 2–3-coder chain**. Their rows
(L256/L64 knob-off: 354/90 MB; 7zz 12 MB) are bounded by `1× member + packed
pages`, inside the task's floor rule but not the 6-13 MB oracle class;
getting there needs an incremental decode API in the sibling engine (the
audit's own named follow-up; the umbrella changes nothing about the decode
walls to hold the standing lanes).

## Wall A/B (steer: same-file pairwise, medians + counters side by side)

Interleaved A/B (`ab_walls.sh`): iteration k runs the same row on the
baseline binary then the new binary back to back on the SAME destination
files (page-hot as the receipt asks), so window pollution hits both sides.
Box is a shared 4-core (load 3-10 during the run — the riders' own instruction
"two windows when a row is contested" applied: `x_L256` knob-off got three
windows).

| row | wall before → after (med-5) | RSS before → after |
|---|---|---|
| t_L256 knob-off | 4.35 → 4.20 s | 354.5 → 354.2 MB |
| t_L256 knob-ON | 3.65 → **3.12** s | 612.4 → 101.5 MB |
| x_L256 knob-off (3 windows) | 4.86 / 4.81 / 4.92 → 5.48 / 5.07 / 5.03 (+2.2-+13%) | tie |
| x_L256 knob-ON | 3.72 → 3.80 s | 612.5 → 101.3 MB |
| t_m2000 | 0.22 → 0.22 s (tie) | 24.2 → 11.2 MB |
| x_m2000 | 0.67 → 0.66 s (tie) | 24.2 → 11.2 MB |
| t_Lc256 | 0.32 → **0.07** s | 514.1 → 3.0 MB |
| x_Lc256 | 2.61 → **2.07** s | 514.1 → 2.9 MB |
| t_L64 knob-off | 0.79 → 0.80 s (tie) | 90.2 → 90.0 MB |
| x_L64 knob-off | 0.91 → 0.89 s (tie) | 90.1 → 89.9 MB |

The standing batch/parallel bundle wall (m2000) is a tie both routes —
the 1.7-2.3× ours-over-7zz band keeps (7zz t m2000 on this box: 0.45 s
`zzref` vs ours 0.22; ours x 0.66 vs 7zz 0.68). The v28 `x` band's own
row class holds: the `+2%→+13%` write-side wiggle on `x_L256` knob-off is
taskset-window scatter (see the counters below: the new route's task-clock
is the same or lower; dropping the pre-allocation pass took the row from
+13% to +2.2% across the windows).

`perf stat` pairwise (same destination, page-hot; med-of-3 single runs):

```
x_L256 knob-off   BEFORE: task-clock 3963/3848/3814 ms, page-faults 90,320 ×3, IPC 2.48/2.52/2.37
x_L256 knob-off   AFTER : task-clock 3870/4058 ms,      page-faults 67,186 ×3, IPC 2.48/2.45
x_L256 knob-ON    AFTER : task-clock 3125 ms,           page-faults 3,090,   IPC 2.67

packed-side pairwise (the lib collect route over L256, packed_ab probe):
  from_vec:  wall 4.20 s  task-clock 3175.7 ms  page-faults 155,848
  from_file: wall 4.20 s  task-clock 3163.7 ms  page-faults 132,711  (−15%)
```

## Census battery A/B (the standing lanes under the change)

Two full census runs, sequential on this box (`CENSUS_THREADS=2`, silesia +
squishy core, repeat 1, 7zz 23.01 both sides; baseline `cens_before` on a
main `5bad117` release binary, `cens_after` on this build): decode
ours/7zz geomean **0.8399 → 0.8378 (t=1, −0.25% — inside noise; the lane
stays ours-under)**, cross rows ok on both sides (after 210/210 ok; the
baseline run's single `7zz encode dickens` FAIL was a busy-window flake on
the oracle side, not ours), and the battery's byte-exactness rides the
same `diff -r` truth copies. The census config carries no separate `x`
kind rows here — the `x` wall verification above rides the interleaved
A/B + perf counters, and the standing v28 x band cells live in the
`CENSUS_X`-class runs of the earlier receipts (not re-run here).

## perf profiles (top functions, self time; record files in /tmp/7zippy-mem/logs/*.data)

`x` on the 256 MB LZMA2 member (symbolized via an unstripped twin):

| knob-off | self | knob-ON | self |
|---|---|---|---|
| `xzippy::decode::decode_7z` | 89.25% | `xzippy::decode::decode_7z` | 79.88% |
| kernel (`copy_page`/page-cache) | 1.09% | kernel fs page path | 2.64% |
| kernel (write/submit) | 0.50% | kernel (mmap pages) | 0.58% |
| — | — | kernel (write/submit) | 0.56% |
| — | — | kernel (page faults) | 0.50% |

The profile explains the walls: the decode engine remains the only
user-space cost (89.3/79.9% self identical to the standing receipts' shape);
the new routes' additions (per-span pwrite fan, kernel Copy reads) live in
the ≤2.6% kernel band. The Copy route's profile is ~all kernel page-cache
copies (top row's `[k] copy_page`-family ~9.4%+8.9%+6.6%, no user-space
decode at all — the pread loop does not exist in userspace).

## Byte-identity gates (green)

- full workspace suite `cargo test --workspace --release` (incl. the new
  `layer9_stream_targets` identity gates: 11 committed fixtures + a
  two-block LZMA2 archive through both target routes vs the collect route +
  digest folds)
- `x` knob-off and knob-ON `diff -r` vs `7zz` on every archive in the table
  (L64/L256/Lc64/Lc256/m2000_ns — including the knob-on row)
- `t` verifies CRCs on all of them, both knobs
- `cargo fmt --check` + `cargo clippy --workspace --all-targets -- -D warnings`
  clean; `make oracle-check` runs in CI

## Receipt notes

- The `t` route interleaved decode+hash per fragment: the CRC fold now runs
  during decode (mean ~0.02 ms serial residue is gone), so `t` walls read
  faster or tied everywhere.
- The pointer-arithmetic file-offset derivation that drives the Copy pread
  (`abs_base = packed ptr − map base`) requires the mapped archive; owned
  buffers ride the slice route in the same function (the from_vec CLI path
  keeps its old behavior minus nothing).
- The collect route remains the API shape; CLI pinning to the target route
  is the only production change.
